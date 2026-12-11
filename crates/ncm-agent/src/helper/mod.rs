//! The root helper: runs as root from a DSM task and accepts only the typed
//! requests of [`ncm_core::protocol`] from the package's own account.
//!
//! - The socket lives in `/run/ncm-helper` (root, group of the package,
//!   0750); the socket itself is 0660.
//! - Each connection's peer is checked with `SO_PEERCRED`: only the package
//!   account (and root) may talk to the helper.
//! - Every request is prechecked; paths are resolved and checked again by
//!   the operation itself.

pub mod discover;
pub mod exec;
pub mod facts;
pub mod fcgi;
pub mod files;
pub mod observe;
pub mod ops;
pub mod perms;
pub mod sys;
pub mod tasks;
pub mod webstation;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use ncm_core::protocol::{self, ManagedFile, Request, Response, WebStation};
use serde_json::{Value, json};

/// Folder of the helper's socket and status.
pub const RUN_DIR: &str = "/run/ncm-helper";

pub struct Config {
    pub socket: PathBuf,
    pub package: String,
}

/// Serves until the package's program changes (exit code 75: the task
/// script then checks the new program before it starts it).
pub fn serve(config: &Config) -> i32 {
    let (pkg_uid, pkg_gid) = match sys::user(&config.package) {
        Some(u) => u,
        None => {
            eprintln!("package user {} missing", config.package);
            return 1;
        }
    };
    let dir = config.socket.parent().unwrap_or(Path::new(RUN_DIR)).to_path_buf();
    if std::fs::create_dir_all(&dir).is_err() {
        return 1;
    }
    let _ = rustix::fs::chown(&dir, Some(rustix::fs::Uid::from_raw(0)), Some(rustix::fs::Gid::from_raw(pkg_gid)));
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o750));
    let _ = std::fs::remove_file(&config.socket);
    let listener = match UnixListener::bind(&config.socket) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("bind: {e}");
            return 1;
        }
    };
    let _ = rustix::fs::chown(&config.socket, Some(rustix::fs::Uid::from_raw(0)), Some(rustix::fs::Gid::from_raw(pkg_gid)));
    let _ = std::fs::set_permissions(&config.socket, std::fs::Permissions::from_mode(0o660));

    let me = std::env::current_exe().ok();
    let own_hash = me.as_deref().and_then(hash_file);
    let package_bin = PathBuf::from(format!("/var/packages/{}/target/bin/ncmanager", config.package));
    write_status(&dir, "ready");

    // Watch for a new package program and for removal of the package.
    let watch_dir = dir.clone();
    let package_root = PathBuf::from(format!("/var/packages/{}", config.package));
    let restart_marker = package_root.join("var/run/helper-restart");
    let started = std::time::SystemTime::now();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(30));
            write_status(&watch_dir, "ready");
            if !package_root.exists() {
                std::process::exit(0);
            }
            if std::fs::metadata(&restart_marker).and_then(|m| m.modified()).is_ok_and(|t| t > started) {
                write_status(&watch_dir, "restarting");
                std::process::exit(75);
            }
            if let (Some(own), Some(new)) = (own_hash.as_deref(), hash_file(&package_bin))
                && own != new
            {
                write_status(&watch_dir, "restarting");
                std::process::exit(75);
            }
        }
    });

    let busy = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let Ok(cred) = rustix::net::sockopt::socket_peercred(&stream) else { continue };
        let uid = cred.uid.as_raw();
        if uid != pkg_uid && uid != 0 {
            let _ = reply(&stream, &Response::fail("peer-refused", ""));
            continue;
        }
        if busy.load(Ordering::SeqCst) >= 8 {
            let _ = reply(&stream, &Response::fail("busy", ""));
            continue;
        }
        let busy = Arc::clone(&busy);
        let package = config.package.clone();
        busy.fetch_add(1, Ordering::SeqCst);
        std::thread::spawn(move || {
            handle(stream, &package);
            busy.fetch_sub(1, Ordering::SeqCst);
        });
    }
    0
}

fn write_status(dir: &Path, state: &str) {
    let status = json!({
        "state": state,
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": protocol::VERSION,
        "pid": std::process::id(),
        "time": ncm_core::now(),
    });
    let path = dir.join("status.json");
    if crate::state::write_atomic(&path, status.to_string().as_bytes(), 0o640).is_ok()
        && let Ok(meta) = std::fs::metadata(dir)
    {
        use std::os::unix::fs::MetadataExt;
        let _ = rustix::fs::chown(&path, None, Some(rustix::fs::Gid::from_raw(meta.gid())));
    }
}

pub fn hash_file(path: &Path) -> Option<String> {
    use sha2::Digest;
    let bytes = std::fs::read(path).ok()?;
    Some(hex::encode(sha2::Sha256::digest(bytes)))
}

fn reply(mut stream: &UnixStream, response: &Response) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(response).unwrap_or_default();
    line.push(b'\n');
    stream.write_all(&line)
}

fn handle(stream: UnixStream, package: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let mut reader = BufReader::new(stream.try_clone().expect("clone socket").take(protocol::MAX_REQUEST as u64));
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || !line.ends_with('\n') {
        let _ = reply(&stream, &Response::fail("request-too-large", ""));
        return;
    }
    let request: Request = match serde_json::from_str(&line) {
        Ok(r) => r,
        Err(e) => {
            let _ = reply(&stream, &Response::fail("request-invalid", e.to_string()));
            return;
        }
    };
    let response = match protocol::precheck(&request) {
        Err(refused) => Response::fail("refused", refused.to_string()),
        Ok(()) => dispatch(request, package),
    };
    let _ = reply(&stream, &response);
}

fn result(r: Result<Value, String>) -> Response {
    match r {
        Ok(v) => Response::ok(v),
        Err(e) => {
            let (code, log) = e.split_once(": ").map_or((e.as_str(), ""), |(c, l)| (c, l));
            let code = if code.chars().all(|c| c.is_ascii_lowercase() || c == '-' || c.is_ascii_digit()) { code } else { "failed" };
            Response::fail(code, ncm_core::secrets::mask_and_tail(if log.is_empty() { &e } else { log }, 2000))
        }
    }
}

/// Runs one request.
pub fn dispatch(request: Request, package: &str) -> Response {
    match request {
        Request::Ping => Response::ok(json!({ "version": env!("CARGO_PKG_VERSION"), "protocol": protocol::VERSION })),
        Request::Facts => result(serde_json::to_value(facts::facts()).map_err(|e| e.to_string())),
        Request::Discover => result(serde_json::to_value(discover::discover()).map_err(|e| e.to_string())),
        Request::Observe { instance, deep } => {
            result(observe::observe(&instance, deep).and_then(|o| serde_json::to_value(o).map_err(|e| e.to_string())))
        }
        Request::ReadFile { file } => result(read_file(&file)),
        Request::ReadBlock { file } => Response::ok(json!({ "content": files::read_block(file) })),
        Request::WriteFile { file, content, backup } => result(write_managed(&file, &content, &backup)),
        Request::WriteBlock { file, body, backup } => result(write_block(file, &body, &backup)),
        Request::WebStation { call, backup } => result(web_station(call, &backup)),
        Request::Occ { instance, args } => {
            let mut filled = Vec::with_capacity(args.len());
            for a in &args {
                match files::fill(a) {
                    Ok(x) => filled.push(x),
                    Err(name) => return Response::fail("secret-missing", name),
                }
            }
            let long = matches!(
                args[0].as_str(),
                "upgrade"
                    | "maintenance:repair"
                    | "db:add-missing-indices"
                    | "db:convert-filecache-bigint"
                    | "app:install"
                    | "app:update"
                    | "maintenance:install"
                    | "files:scan"
            );
            let out = observe::occ(&instance, &filled, if long { 3600 } else { 300 });
            let text = files::mask(&out.text());
            if out.ok() {
                Response {
                    ok: true,
                    error: String::new(),
                    log: ncm_core::secrets::mask_and_shorten(&text, 4000),
                    data: json!({ "output": ncm_core::secrets::mask_and_shorten(&text, 20000) }),
                }
            } else {
                Response::fail(if out.timed_out { "occ-timeout" } else { "occ-failed" }, ncm_core::secrets::mask_and_shorten(&text, 4000))
            }
        }
        Request::Permissions { instance, mode } => {
            let data = observe::php_code(
                &instance,
                "$CONFIG=[];include 'config/config.php';echo \"\\n@@NCM@@\".json_encode($CONFIG['datadirectory']??'');",
                30,
            );
            let data_dir: Option<String> = data.stdout.split_once("@@NCM@@").and_then(|(_, j)| serde_json::from_str(j.trim()).ok());
            result(perms::apply(&instance.path, data_dir.as_deref(), mode).map(|n| json!({ "changed": n })))
        }
        Request::RemoveEaDir { instance } => result(perms::remove_eadir(&instance.path).map(|n| json!({ "removed": n }))),
        Request::EnsureFolder { path, uid, gid, mode } => result(ensure_folder(&path, uid, gid, mode)),
        Request::Compose { project, action } => result(ops::compose(&project, action).map(|log| json!({ "log": log }))),
        Request::SysctlApply => result(ops::sysctl_apply().map(|log| json!({ "log": log }))),
        Request::CronTask { spec } => result(tasks::ensure_cron(&spec).map(|id| json!({ "id": id }))),
        Request::EnsureSecret { name } => {
            result(files::ensure_secret(&name).map(|new| json!({ "created": new })).map_err(|e| e.to_string()))
        }
        Request::SetSecret { name, value } => result(files::set_secret(&name, &value).map(|()| json!({})).map_err(|e| e.to_string())),
        Request::DumpDatabase { instance, target_dir } => result(ops::dump_database(&instance, &target_dir)),
        Request::Restore { backup } => result(restore(&backup)),
        Request::BackupConfig { instance, backup } => result(backup_config(&instance, &backup)),
        Request::Probe { fqdn, path } => result(ops::probe(&fqdn, &path)),
        Request::Updater { instance } => result(ops::updater(&instance).map(|log| json!({ "log": log }))),
        Request::Logs { instance } => result(ops::logs(&instance)),
        Request::FetchNextcloud { webroot, major } => result(ops::fetch_nextcloud(&webroot, major)),
        Request::SetUserPassword { instance, user, password } => result(ops::set_user_password(&instance, &user, &password)),
        Request::SetFavicon { instance } => result(ops::set_favicon(&instance)),
        Request::Diagnostics => result(ops::diagnostics(package)),
        Request::Retire => result(tasks::remove_helper_task().map(|()| json!({}))),
    }
}

fn read_file(file: &ManagedFile) -> Result<Value, String> {
    let t = files::target(file)?;
    let content = std::fs::read_to_string(&t.path).unwrap_or_default();
    let managed = t.project.as_ref().is_some_and(|p| p.join(files::PROJECT_MARKER).exists());
    Ok(json!({ "content": files::mask(&content), "exists": t.path.exists(), "managed": managed }))
}

fn write_managed(file: &ManagedFile, content: &str, backup: &str) -> Result<Value, String> {
    let t = files::target(file)?;
    if let Some(project) = &t.project {
        if !files::project_writable(project) {
            return Err("project-not-managed".into());
        }
        std::fs::create_dir_all(project.join("conf")).map_err(|e| e.to_string())?;
        let marker = project.join(files::PROJECT_MARKER);
        if !marker.exists() {
            files::write_file(&marker, b"Managed by Manager for Nextcloud.\n", 0o644, 0, 0)?;
        }
    }
    let filled = files::fill(content).map_err(|name| format!("secret-missing: {name}"))?;
    files::backup_file(backup, &t.path)?;
    if let ManagedFile::NginxUserConf { service } = file {
        if !webstation::services().iter().any(|s| &s.id == service) {
            return Err("service-missing".into());
        }
        let found = ncm_core::config::nginx::forbidden_directives(&filled);
        if !found.is_empty() || !ncm_core::config::nginx::braces_balanced(&filled) {
            return Err(format!("nginx-unsafe: {}", found.join(", ")));
        }
        if let Some(dir) = t.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let before = std::fs::read(&t.path).ok();
        files::write_file(&t.path, filled.as_bytes(), t.mode, 0, 0)?;
        let test = exec::Run::new("/usr/bin/nginx", ["-t"]).timeout(30).run();
        if !test.ok() {
            match before {
                Some(b) => files::write_file(&t.path, &b, t.mode, 0, 0)?,
                None => {
                    let _ = std::fs::remove_file(&t.path);
                }
            }
            return Err(format!("nginx-test-failed: {}", test.text()));
        }
        let reload = exec::Run::new("/usr/syno/bin/synosystemctl", ["reload", "nginx"]).timeout(60).run();
        return Ok(json!({ "path": t.path, "reload": reload.ok() }));
    }
    files::write_file(&t.path, filled.as_bytes(), t.mode, 0, 0)?;
    if let ManagedFile::PhpCliIni { php } = file {
        // A broken ini makes every occ call fail: check it at once.
        let bin = ncm_core::config::php::php_binary(php);
        let check = exec::Run::new(&bin, ["-r", "echo 'ok';"]).timeout(30).run();
        if !check.stdout.contains("ok") || check.stderr.contains("PHP Warning") && check.stderr.contains("Syntax error") {
            let manifest = files::load_manifest(backup).ok_or("backup-missing")?;
            files::restore_files(&manifest)?;
            return Err(format!("php-ini-test-failed: {}", check.text()));
        }
    }
    Ok(json!({ "path": t.path }))
}

fn write_block(file: ncm_core::protocol::BlockFile, body: &str, backup: &str) -> Result<Value, String> {
    let path = files::write_block(file, body, backup)?;
    if path.is_empty() {
        return Ok(json!({ "changed": false }));
    }
    if file == ncm_core::protocol::BlockFile::ApacheUserConf {
        let test = exec::Run::new("/usr/local/bin/httpd24", ["-t", "-f", "/usr/local/etc/apache24/conf/httpd24.conf"]).timeout(30).run();
        if !test.ok() {
            if let Some(m) = files::load_manifest(backup) {
                files::restore_files(&m)?;
            }
            return Err(format!("apache-test-failed: {}", test.text()));
        }
        let reload = exec::Run::new("/usr/syno/bin/synosystemctl", ["reload", "pkg-apache24"]).timeout(60).run();
        if !reload.ok() {
            let _ = exec::Run::new("/usr/syno/bin/synosystemctl", ["restart", "pkg-apache24"]).timeout(120).run();
        }
    }
    Ok(json!({ "changed": true, "path": path }))
}

fn web_station(call: WebStation, backup: &str) -> Result<Value, String> {
    match call {
        WebStation::PhpProfile { profile } => {
            let profile = serde_json::from_str::<Value>(&files::fill(&profile.to_string()).map_err(|n| format!("secret-missing: {n}"))?)
                .map_err(|e| e.to_string())?;
            if let Some(uuid) = profile.get("uuid").and_then(Value::as_str)
                && let Some(old) = webstation::php_profile(uuid)
            {
                files::backup_profile(backup, old)?;
            }
            webstation::put_php_profile(&profile).map(|uuid| json!({ "uuid": uuid }))
        }
        WebStation::CreateService { root, backend, php_profile, display_name, timeout } => {
            webstation::create_service(&root, backend, &php_profile, &display_name, timeout).map(|id| json!({ "id": id }))
        }
        WebStation::ServiceTimeouts { service, timeout } => webstation::service_timeouts(&service, timeout).map(|()| json!({})),
        WebStation::CreatePortal { service, fqdn, hsts } => webstation::create_portal(&service, &fqdn, hsts).map(|id| json!({ "id": id })),
        WebStation::PortalHsts { portal, hsts } => webstation::portal_hsts(&portal, hsts).map(|()| json!({})),
        WebStation::ReverseProxy { fqdn, port, timeout, hsts } => webstation::reverse_proxy(&fqdn, port, timeout, hsts).map(|()| json!({})),
    }
}

/// Whether a folder may be given to `uid:gid`: root, the container accounts
/// of the generated compose files, or DSM's `http` as `/etc/passwd` has it.
fn folder_owner_allowed(uid: u32, gid: u32, http: Option<(u32, u32)>) -> bool {
    use ncm_core::config::compose::{MARIADB_UID, REDIS_UID, WWW_DATA_UID};
    uid == gid && ([0, WWW_DATA_UID, MARIADB_UID, REDIS_UID].contains(&uid) || http == Some((uid, gid)))
}

/// Creates a folder for `uid:gid` with `mode`. Owner, mode and ACL are only
/// set on a folder this request created; an existing folder is accepted
/// when it already belongs to `uid:gid` and left as it is, otherwise refused.
fn ensure_folder(path: &str, uid: u32, gid: u32, mode: u32) -> Result<Value, String> {
    if !folder_owner_allowed(uid, gid, sys::user("http")) || !protocol::FOLDER_MODES.contains(&mode) {
        return Err("owner-refused".into());
    }
    let real = files::resolve(Path::new(path)).map_err(|e| e.to_string())?;
    let s = real.to_string_lossy().into_owned();
    if !protocol::valid_folder_request(&s, uid, gid, mode) {
        return Err("path-refused".into());
    }
    match std::fs::symlink_metadata(&real) {
        Ok(meta) => return existing_folder(&s, &meta, uid, gid),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    // A folder right below a volume becomes a shared folder, so Hyper Backup,
    // File Station and snapshots see it.
    let parts: Vec<&str> = s.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() == 2 {
        let out =
            exec::Run::new("/usr/syno/sbin/synoshare", ["--add", parts[1], "Nextcloud (Manager for Nextcloud)", &s, "", "", "", "1", "0"])
                .timeout(120)
                .run();
        if !out.ok() {
            return Err(format!("share-failed: {}", out.text()));
        }
        if !real.exists() {
            std::fs::create_dir(&real).map_err(|e| e.to_string())?;
        }
    } else {
        if let Some(parent) = real.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        // Fails if something appeared in the meantime: only a new folder is ours.
        std::fs::create_dir(&real).map_err(|e| format!("folder-exists: {e}"))?;
    }
    let dir = open_dir_nofollow(&real)?;
    let before = rustix::fs::fstat(&dir).map_err(|e| e.to_string())?;
    // Folders made below a share inherit an ACL; the containers need plain
    // modes. Only this request's new folder (or new share) is touched.
    let _ = exec::Run::new("/usr/syno/bin/synoacltool", ["-del", &s]).timeout(30).run();
    if !same_folder(&real, &before) {
        return Err("folder-replaced".into());
    }
    rustix::fs::fchown(&dir, Some(rustix::fs::Uid::from_raw(uid)), Some(rustix::fs::Gid::from_raw(gid))).map_err(|e| e.to_string())?;
    rustix::fs::fchmod(&dir, rustix::fs::Mode::from_raw_mode(mode)).map_err(|e| e.to_string())?;
    Ok(json!({ "path": s, "created": true }))
}

/// An existing folder is fine only when it already has the wanted owner.
fn existing_folder(path: &str, meta: &std::fs::Metadata, uid: u32, gid: u32) -> Result<Value, String> {
    use std::os::unix::fs::MetadataExt;
    if !meta.file_type().is_dir() {
        return Err(format!("folder-not-directory: {path}"));
    }
    if (meta.uid(), meta.gid()) != (uid, gid) {
        return Err(format!("folder-owner-mismatch: {path} belongs to {}:{}, expected {uid}:{gid}", meta.uid(), meta.gid()));
    }
    Ok(json!({ "path": path, "created": false }))
}

fn open_dir_nofollow(path: &Path) -> Result<rustix::fd::OwnedFd, String> {
    use rustix::fs::{Mode, OFlags};
    rustix::fs::open(path, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty())
        .map_err(|e| format!("folder-open: {e}"))
}

/// The path still names the folder that was opened (no link swapped in).
fn same_folder(path: &Path, opened: &rustix::fs::Stat) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir() && m.dev() == opened.st_dev && m.ino() == opened.st_ino)
}

fn backup_config(instance: &ncm_core::protocol::InstanceRef, backup: &str) -> Result<Value, String> {
    if instance.kind != ncm_api::InstanceKind::Native {
        return Ok(json!({ "skipped": true }));
    }
    // The same checks as before `occ` runs: no links, config.php of `http`.
    let (real, _) = observe::native_target(&instance.path).map_err(|e| format!("path-refused: {e}"))?;
    files::backup_file(backup, &Path::new(&real).join("config/config.php"))?;
    Ok(json!({}))
}

fn restore(backup: &str) -> Result<Value, String> {
    let manifest = files::load_manifest(backup).ok_or("backup-missing")?;
    let profiles = files::restore_files(&manifest)?;
    for p in &profiles {
        webstation::put_php_profile(p)?;
    }
    // Reload what may read the restored files.
    let _ = exec::Run::new("/usr/bin/nginx", ["-t"])
        .timeout(30)
        .run()
        .ok()
        .then(|| exec::Run::new("/usr/syno/bin/synosystemctl", ["reload", "nginx"]).timeout(60).run());
    let _ = exec::Run::new("/usr/syno/bin/synosystemctl", ["reload", "pkg-apache24"]).timeout(60).run();
    Ok(json!({ "items": manifest.items.len(), "profiles": profiles.len() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_owners_are_fixed() {
        let http = Some((1023, 1023));
        assert!(folder_owner_allowed(0, 0, http));
        assert!(folder_owner_allowed(33, 33, http));
        assert!(folder_owner_allowed(999, 999, http));
        assert!(folder_owner_allowed(1023, 1023, http));
        // http only as /etc/passwd has it
        assert!(!folder_owner_allowed(1023, 1023, None));
        assert!(!folder_owner_allowed(1024, 1024, http));
        // the package's own account or a root group
        assert!(!folder_owner_allowed(1026, 1026, http));
        assert!(!folder_owner_allowed(1023, 0, http));
    }

    #[test]
    fn existing_folders_are_never_changed() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let meta = std::fs::symlink_metadata(dir.path()).unwrap();
        let path = dir.path().to_string_lossy().into_owned();
        // Same owner: accepted as it is.
        let ok = existing_folder(&path, &meta, meta.uid(), meta.gid()).unwrap();
        assert_eq!(ok["created"], false);
        // Another owner: refused with a clear code, nothing changes.
        let err = existing_folder(&path, &meta, meta.uid() + 1, meta.gid() + 1).unwrap_err();
        assert!(err.starts_with("folder-owner-mismatch: "), "{err}");
        assert_eq!(std::fs::metadata(dir.path()).unwrap().uid(), meta.uid());
        // A file or a link is no folder.
        std::fs::write(dir.path().join("f"), "").unwrap();
        std::os::unix::fs::symlink(dir.path(), dir.path().join("l")).unwrap();
        for name in ["f", "l"] {
            let m = std::fs::symlink_metadata(dir.path().join(name)).unwrap();
            assert!(existing_folder(&path, &m, m.uid(), m.gid()).unwrap_err().starts_with("folder-not-directory"));
        }
    }

    #[test]
    fn opened_folders_are_checked_again() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        std::fs::create_dir(&a).unwrap();
        let fd = open_dir_nofollow(&a).unwrap();
        let st = rustix::fs::fstat(&fd).unwrap();
        assert!(same_folder(&a, &st));
        // Swapped for a link to another folder after it was opened.
        std::fs::remove_dir(&a).unwrap();
        std::os::unix::fs::symlink(dir.path(), &a).unwrap();
        assert!(!same_folder(&a, &st));
        assert!(open_dir_nofollow(&a).is_err());
    }
}
