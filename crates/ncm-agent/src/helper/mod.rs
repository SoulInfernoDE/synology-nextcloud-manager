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
pub mod feeds;
pub mod files;
mod logview;
pub mod moveimport;
pub mod movepkg;
pub mod notify;
pub mod observe;
pub mod ops;
mod own;
pub mod perms;
pub mod redis;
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

use ncm_core::config::guard;
use ncm_core::protocol::{self, InstanceRef, ManagedFile, Request, Response, WebStation};
use serde_json::{Value, json};

/// Folder of the helper's socket and status.
///
/// Each package has its own: when one is removed, its task clears the folder
/// up to half a minute later, and the other may be installed by then.
pub const RUN_DIR: &str = if crate::state::COMMUNITY { "/run/ncm-helper-community" } else { "/run/ncm-helper" };

/// The helper's socket.
pub fn socket() -> PathBuf {
    Path::new(RUN_DIR).join("helper.sock")
}

pub struct Config {
    pub socket: PathBuf,
    pub package: String,
}

/// Serves until the package's program changes (exit code 75: the task
/// script then checks the new program before it starts it).
pub fn serve(config: &Config) -> i32 {
    let (pkg_uid, pkg_gid) = match sys::user(&crate::state::account(&config.package)) {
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
    let busy = Arc::new(AtomicUsize::new(0));
    let working = Arc::clone(&busy);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(30));
            write_status(&watch_dir, "ready");
            // Never in the middle of a change: a file written and a service
            // not started again would be left behind.
            if working.load(Ordering::SeqCst) > 0 {
                continue;
            }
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
    let _ = reply(&stream, &mask_response(response));
}

/// The stored secrets with their placeholders, longest first.
fn secret_values() -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = ncm_core::config::secret::ALL
        .iter()
        .filter_map(|name| files::secret(name).map(|v| (v, ncm_core::config::secret(name))))
        .filter(|(v, _)| v.chars().count() >= 4)
        .collect();
    list.sort_by_key(|(v, _)| std::cmp::Reverse(v.len()));
    list
}

fn mask_with(text: &str, secrets: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (value, placeholder) in secrets {
        if out.contains(value.as_str()) {
            out = out.replace(value.as_str(), placeholder);
        }
    }
    out
}

fn mask_value(v: &mut Value, secrets: &[(String, String)]) {
    match v {
        Value::String(s) => *s = mask_with(s, secrets),
        Value::Array(items) => items.iter_mut().for_each(|i| mask_value(i, secrets)),
        Value::Object(map) => {
            let entries: Vec<(String, Value)> = std::mem::take(map).into_iter().collect();
            for (k, mut x) in entries {
                mask_value(&mut x, secrets);
                map.insert(mask_with(&k, secrets), x);
            }
        }
        _ => {}
    }
}

/// Every answer leaves the helper with every stored secret replaced by its
/// placeholder: error codes, logs and data alike. Parser output of `httpd
/// -t` or `nginx -t` may quote a filled-in line, `occ` may print values.
pub fn mask_response(mut r: Response) -> Response {
    let secrets = secret_values();
    if secrets.is_empty() {
        return r;
    }
    r.error = mask_with(&r.error, &secrets);
    r.log = mask_with(&r.log, &secrets);
    mask_value(&mut r.data, &secrets);
    r
}

/// A short excerpt of a parser's output: secrets and personal data masked
/// first, then only the last lines, each shortened.
fn excerpt(text: &str) -> String {
    let masked = files::mask(text);
    let lines: Vec<String> = masked.lines().filter(|l| !l.trim().is_empty()).map(|l| ncm_core::secrets::mask_and_shorten(l, 200)).collect();
    lines[lines.len().saturating_sub(3)..].join("\n")
}

fn result(r: Result<Value, String>) -> Response {
    match r {
        Ok(v) => Response::ok(v),
        Err(e) => {
            let (code, log) = e.split_once(": ").map_or((e.as_str(), ""), |(c, l)| (c, l));
            let code = if code.chars().all(|c| c.is_ascii_lowercase() || c == '-' || c.is_ascii_digit()) { code } else { "failed" };
            // Mask before the tail is cut, so no part of a secret survives.
            let log = files::mask(if log.is_empty() { &e } else { log });
            Response::fail(code, ncm_core::secrets::mask_and_tail(&log, 2000))
        }
    }
}

/// Runs one request.
pub fn dispatch(request: Request, package: &str) -> Response {
    match request {
        Request::Ping => Response::ok(
            json!({ "version": env!("CARGO_PKG_VERSION"), "protocol": protocol::VERSION, "task": tasks::helper_task_exists() }),
        ),
        Request::Facts => result(serde_json::to_value(facts::facts()).map_err(|e| e.to_string())),
        Request::Discover { roots } => result(serde_json::to_value(discover::discover(&roots)).map_err(|e| e.to_string())),
        Request::Observe { instance, deep } => {
            result(observe::observe(&instance, deep).and_then(|o| serde_json::to_value(o).map_err(|e| e.to_string())))
        }
        Request::ReadFile { file } => result(read_file(&file)),
        Request::ReadBlock { file } => Response::ok(json!({ "content": files::read_block(file) })),
        Request::WriteFile { file, content, backup } => result(write_managed(&file, &content, &backup)),
        Request::WriteBlock { file, body, backup } => result(write_block(file, &body, &backup)),
        Request::WebStation { call, backup } => result(web_station(call, &backup)),
        Request::Occ { instance, args } => {
            if args[0] == "config:system:set" && args.iter().any(|a| a.contains(ncm_core::config::SECRET_PREFIX)) {
                return result(occ_set_secret(&instance, &args));
            }
            // Only the installer takes a secret as argument (a known limit);
            // the precheck refuses placeholders everywhere else.
            let mut filled = Vec::with_capacity(args.len());
            for a in &args {
                if args[0] != "maintenance:install" {
                    filled.push(a.clone());
                    continue;
                }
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
            let out = observe::occ(&instance, &filled, if long { ncm_core::protocol::LONG_WORK_SECONDS } else { 300 });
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
        Request::ListRedisExtension { php, backup } => {
            result(files::list_redis_extension(&php, &backup).map(|changed| json!({ "changed": changed })))
        }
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
        Request::Logs { instance, seen } => result(ops::logs(&instance, seen)),
        Request::LogFiles { instance } => result(logview::files(&instance)),
        Request::LogRead { instance, file, before, level, search, names } => {
            result(logview::read(&instance, &file, before, level, &search, names))
        }
        Request::LogClear { instance, backup } => result(logview::clear(&instance, backup)),
        Request::LogDelete { instance, name } => result(logview::delete(&instance, &name)),
        Request::FetchNextcloud { webroot, major } => result(ops::fetch_nextcloud(&webroot, major)),
        Request::SetUserPassword { instance, user, password } => result(ops::set_user_password(&instance, &user, &password)),
        Request::SetFavicon { instance } => result(ops::set_favicon(&instance)),
        Request::Diagnostics => result(ops::diagnostics(package)),
        Request::Retire => result(tasks::remove_helper_task().map(|()| json!({}))),
        Request::RedisSources { uses } => result(redis::sources(&uses)),
        Request::TakeRedisPassword { instance } => result(redis::take_password(&instance)),
        Request::OwnServicePreview { kind, used, values } => result(own::preview(kind, &used, &values)),
        Request::OwnServiceApply { kind, used, values, digest, backup } => result(own::apply(kind, &used, &values, &digest, &backup)),
        Request::ImageTags { repo, names } => result(redis::image_tags(repo, &names)),
        Request::ServicePreview { kind, used, image } => result(own::service_preview(kind, &used, &image)),
        Request::ServiceApply { kind, used, image, digest, backup, undo } => {
            result(own::service_apply(kind, &used, &image, &digest, &backup, undo))
        }
        Request::AddSynoCommunity => result(feeds::add_synocommunity()),
        Request::RedisCheck { instance, host, port, secret, dbindex } => {
            result(redis::check(&instance, &host, port, secret.as_deref(), dbindex))
        }
        Request::PackageRestart { .. } => result(redis::restart_package()),
        Request::CronDisable { name } => result(tasks::disable_cron(&name).map(|()| json!({}))),
        Request::MoveExport { instance, target_dir, passphrase, recipient, kind, project, profile } => {
            result(movepkg::export(&movepkg::ExportRequest {
                instance: &instance,
                target_dir: &target_dir,
                passphrase: &passphrase,
                recipient: &recipient,
                kind,
                project: &project,
                profile: profile.map(|p| *p),
            }))
        }
        Request::MovePackageInfo { dir } => result(movepkg::info(&dir)),
        Request::MovePackageDelete { dir } => result(movepkg::delete(&dir)),
        Request::MoveInspect { dir, passphrase } => result(movepkg::inspect(&dir, &passphrase)),
        Request::MoveImport { dir, passphrase, part, path_map, database_root_password } => {
            result(moveimport::import(&dir, &passphrase, part, &path_map, &database_root_password))
        }
        Request::MoveImports => Response::ok(moveimport::imports()),
        Request::NotifyProblems { names, count } => Response::ok(json!({ "sent": notify::problems(&names, count) })),
        Request::NotifyBackupFailed { name } => Response::ok(json!({ "sent": notify::backup_failed(&name) })),
        Request::MoveDiscard { instance } => result(moveimport::discard(&instance)),
        Request::MoveBack { instance } => {
            let off = observe::occ(&instance, &["maintenance:mode".to_string(), "--off".to_string()], 300);
            if !off.ok() {
                return Response::fail("occ-failed", ncm_core::secrets::mask_and_shorten(&files::mask(&off.text()), 2000));
            }
            result(tasks::set_cron(&instance, true).map(|names| json!({ "started_tasks": names })))
        }
        Request::MovePackageRead { dir, file, offset, length } => result(movepkg::read_chunk(&dir, &file, offset, length)),
        Request::MovePackageWrite { dir, file, offset, data } => result(movepkg::write_chunk(&dir, &file, offset, &data)),
    }
}

/// A copy of a shared PHP profile for one service: the copy gets the
/// service, and an nginx configuration of the manager follows to the new
/// pool. Nothing else changes.
fn own_php_profile(service: &str, from: &str, name: &str, backup: &str) -> Result<Value, String> {
    let found = webstation::services().into_iter().find(|s| s.id == service).ok_or("service-missing")?;
    if found.php_profile_uuid.as_deref() != Some(from) {
        return Err("profile-changed".into());
    }
    // Only a service that holds a Nextcloud.
    if !std::path::Path::new(&found.root).join("occ").is_file() {
        return Err("not-nextcloud".into());
    }
    if webstation::php_profile_by_name(name).is_some() {
        return Err("profile-exists".into());
    }
    let old = webstation::php_profile(from).ok_or("profile-missing")?;
    let mut copy = old.clone();
    if let Some(o) = copy.as_object_mut() {
        for k in ["uuid", "error", "user", "group", "default_profile"] {
            o.remove(k);
        }
    }
    copy["profile_name"] = json!(name);
    let uuid = webstation::put_php_profile(&copy)?;
    if let Err(e) = webstation::service_php(service, &uuid) {
        let _ = webstation::delete_php_profile(&uuid);
        return Err(e);
    }
    // The manager's nginx configuration names the pool's socket.
    if found.backend_name == "nginx"
        && let Some(path) = ncm_core::config::nginx::user_conf_path(service)
        && let Ok(text) = std::fs::read_to_string(&path)
    {
        let old_socket = format!("/run/php-fpm/php-{from}.sock");
        if text.contains(&old_socket) {
            let text = text.replace(&old_socket, &format!("/run/php-fpm/php-{uuid}.sock"));
            if let Err(e) = write_managed(&ManagedFile::NginxUserConf { service: service.to_string() }, &text, backup) {
                let _ = webstation::service_php(service, from);
                let _ = webstation::delete_php_profile(&uuid);
                return Err(e);
            }
        }
    }
    Ok(json!({ "uuid": uuid, "name": name }))
}

fn read_file(file: &ManagedFile) -> Result<Value, String> {
    let t = files::target(file)?;
    let content = std::fs::read_to_string(&t.path).unwrap_or_default();
    let managed = t.project.as_ref().is_some_and(|p| p.join(files::PROJECT_MARKER).exists());
    Ok(json!({ "content": files::mask(&content), "exists": t.path.exists(), "managed": managed }))
}

pub(crate) fn write_managed(file: &ManagedFile, content: &str, backup: &str) -> Result<Value, String> {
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
    let mut filled = files::fill(content).map_err(|name| format!("secret-missing: {name}"))?;
    if let ManagedFile::PhpCliIni { php } = file {
        // A file of the user's own may load the extensions already.
        filled = ncm_core::config::cli_ini::without_loaded(&filled, &observe::php_cli_files(php));
    }
    // What root (or a program root starts) will read: checked filled in.
    guard::managed_file(file, &filled).map_err(|e| format!("content-refused: {e}"))?;
    files::backup_file(backup, &t.path)?;
    if let ManagedFile::NginxUserConf { service } = file {
        if !webstation::services().iter().any(|s| &s.id == service) {
            return Err("service-missing".into());
        }
        if !ncm_core::config::nginx::braces_balanced(&filled) {
            return Err("nginx-unsafe: braces".into());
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
            return Err(format!("nginx-test-failed: {}", excerpt(&test.text())));
        }
        let reload = exec::Run::new("/usr/syno/bin/synosystemctl", ["reload", "nginx"]).timeout(60).run();
        return Ok(json!({ "path": t.path, "reload": reload.ok() }));
    }
    files::write_file(&t.path, filled.as_bytes(), t.mode, 0, 0)?;
    if let ManagedFile::PhpCliIni { php } = file {
        // A broken ini makes every occ call fail: check it at once. Never
        // as root: the ini decides what PHP loads before any code runs.
        let bin = ncm_core::config::php::php_binary(php);
        let (uid, gid) = sys::user("http").ok_or("http-user-missing")?;
        let check = exec::Run::new(&bin, ["-r", "echo 'ok';"]).cwd("/tmp").user(uid, gid).timeout(30).run();
        if !check.stdout.contains("ok") || check.stderr.contains("PHP Warning") && check.stderr.contains("Syntax error") {
            let manifest = files::load_manifest(backup).ok_or("backup-missing")?;
            files::restore_files(&manifest)?;
            return Err(format!("php-ini-test-failed: {}", excerpt(&check.text())));
        }
    }
    Ok(json!({ "path": t.path }))
}

pub(crate) fn write_block(file: ncm_core::protocol::BlockFile, body: &str, backup: &str) -> Result<Value, String> {
    let filled = files::fill(body).map_err(|name| format!("secret-missing: {name}"))?;
    guard::block_file(file, &filled).map_err(|e| format!("content-refused: {e}"))?;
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
            return Err(format!("apache-test-failed: {}", excerpt(&test.text())));
        }
        let reload = exec::Run::new("/usr/syno/bin/synosystemctl", ["reload", "pkg-apache24"]).timeout(60).run();
        if !reload.ok() {
            let _ = exec::Run::new("/usr/syno/bin/synosystemctl", ["restart", "pkg-apache24"]).timeout(120).run();
        }
    }
    Ok(json!({ "changed": true, "path": path }))
}

pub(crate) fn web_station(call: WebStation, backup: &str) -> Result<Value, String> {
    match call {
        WebStation::PhpProfile { profile, managed, keep } => {
            let profile = serde_json::from_str::<Value>(&files::fill(&profile.to_string()).map_err(|n| format!("secret-missing: {n}"))?)
                .map_err(|e| e.to_string())?;
            guard::php_profile(&profile).map_err(|e| format!("content-refused: {e}"))?;
            let old = profile
                .get("uuid")
                .and_then(Value::as_str)
                .and_then(webstation::php_profile)
                .or_else(|| profile.get("profile_name").and_then(Value::as_str).and_then(webstation::php_profile_by_name));
            let mut profile = profile;
            if let Some(old) = old {
                // Change, never replace: Web Station drops what an update
                // leaves out. What is not the manager's comes from Web
                // Station as it is now, unmasked.
                if keep || !managed.is_empty() {
                    profile = ncm_core::config::php::onto(Some(&old), profile, &managed);
                    if let Some(uuid) = old.get("uuid") {
                        profile["uuid"] = uuid.clone();
                    }
                }
                files::backup_profile(backup, old)?;
            }
            webstation::put_php_profile(&profile).map(|uuid| json!({ "uuid": uuid }))
        }
        WebStation::OwnPhpProfile { service, from, name } => own_php_profile(&service, &from, &name, backup),
        WebStation::CreateService { root, backend, php_profile, display_name, timeout } => {
            // Web Station gives `http` access to the root: only a Nextcloud webroot.
            let real = std::fs::canonicalize(&root).map_err(|e| format!("path-refused: {e}"))?;
            let real_s = real.to_string_lossy().into_owned();
            if !ncm_core::validate::valid_volume_path(&real_s)
                || real_s.split('/').count() < 4
                || !real.join("occ").is_file()
                || !real.join("version.php").is_file()
            {
                return Err("path-refused".into());
            }
            webstation::create_service(&real_s, backend, &php_profile, &display_name, timeout).map(|id| json!({ "id": id }))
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
    // Projects the plan created (their compose file did not exist before)
    // stop before their files go away.
    for item in &manifest.items {
        if let files::Item::File { path, before: None, .. } = item
            && let Some(project) = path.strip_suffix("/compose.yaml")
            && Path::new(project).join(files::PROJECT_MARKER).is_file()
        {
            let _ = ops::compose(project, ncm_core::protocol::ComposeAction::Down);
        }
    }
    // The user's own services: refused before anything else goes back, if
    // their files were changed since.
    for item in manifest.items.iter().rev() {
        if let files::Item::OwnService(u) = item {
            own::undo(u)?;
        }
    }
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
    // Containers read their configuration only when they start; kernel
    // values only when they are applied.
    let mut projects = std::collections::BTreeSet::new();
    let mut sysctl = false;
    for item in &manifest.items {
        if let files::Item::File { path, .. } = item {
            let path = Path::new(path);
            sysctl |= path == Path::new("/etc/sysctl.conf");
            for dir in path.ancestors().skip(1).take(2) {
                if dir.join(files::PROJECT_MARKER).is_file() && dir.join("compose.yaml").is_file() {
                    projects.insert(dir.to_string_lossy().into_owned());
                }
            }
        }
    }
    if sysctl {
        ops::sysctl_apply()?;
    }
    let package_conf = manifest.items.iter().any(|item| match item {
        files::Item::File { path, .. } => {
            path == ncm_core::config::redis::PACKAGE_CONF
                || regex::Regex::new(r"^/volume[0-9]+/@appdata/redis/redis\.conf$").expect("static regex").is_match(path)
        }
        _ => false,
    });
    if package_conf && Path::new("/var/packages/redis").exists() {
        let _ = redis::restart_package();
    }
    for project in &projects {
        ops::compose(project, ncm_core::protocol::ComposeAction::Restart)?;
    }
    Ok(json!({ "items": manifest.items.len(), "profiles": profiles.len(), "restarted": projects.len() }))
}

/// `occ config:system:set` of a secret: the value goes to `occ
/// config:import` on standard input, never on a command line (which every
/// account on the NAS can read in the process list).
fn occ_set_secret(instance: &InstanceRef, args: &[String]) -> Result<Value, String> {
    let keys: Vec<&str> = args[1..].iter().map(String::as_str).filter(|a| !a.starts_with('-')).collect();
    let placeholder = args.iter().find_map(|a| a.strip_prefix("--value=")).ok_or("refused: value")?;
    let value = files::fill(placeholder).map_err(|n| format!("secret-missing: {n}"))?;
    let (top, entry) = match keys.as_slice() {
        [key] => ((*key).to_string(), Value::String(value)),
        [key, sub] => {
            // `config:import` replaces a whole top-level value: merge into
            // what is there.
            let current = observe::occ(instance, &["config:system:get".into(), (*key).to_string(), "--output=json".into()], 120);
            let mut object = if current.ok() {
                serde_json::from_str::<Value>(current.stdout.trim()).ok().filter(Value::is_object).unwrap_or_else(|| json!({}))
            } else {
                json!({})
            };
            object[*sub] = Value::String(value);
            ((*key).to_string(), object)
        }
        _ => return Err("refused: key".into()),
    };
    let mut system = serde_json::Map::new();
    system.insert(top, entry);
    let body = json!({ "system": system }).to_string().into_bytes();
    let out = occ_stdin(instance, &["config:import".into()], body, 300);
    if out.ok() {
        Ok(json!({ "output": "" }))
    } else {
        Err(format!("{}: {}", if out.timed_out { "occ-timeout" } else { "occ-failed" }, excerpt(&out.text())))
    }
}

/// Runs `occ` like [`observe::occ`], with data on standard input.
fn occ_stdin(i: &InstanceRef, args: &[String], input: Vec<u8>, timeout: u64) -> exec::Output {
    match i.kind {
        ncm_api::InstanceKind::Native => {
            let Some((uid, gid)) = observe::owner(&i.path) else { return exec::Output { stderr: "owner".into(), ..Default::default() } };
            let bin = ncm_core::config::php::php_binary(&i.php);
            let mut full = vec![
                "-d".to_string(),
                "memory_limit=1G".into(),
                "-d".into(),
                "apc.enable_cli=1".into(),
                format!("{}/occ", i.path),
                "--no-interaction".into(),
            ];
            full.extend(args.iter().cloned());
            exec::Run::new(&bin, full).cwd(&i.path).user(uid, gid).stdin(input).timeout(timeout).run()
        }
        _ => {
            let mut full = vec![
                "exec".to_string(),
                "-i".into(),
                "-u".into(),
                "www-data".into(),
                i.container.clone(),
                "php".into(),
                "occ".into(),
                "--no-interaction".into(),
            ];
            full.extend(args.iter().cloned());
            exec::Run::new("/usr/local/bin/docker", full).stdin(input).timeout(timeout).run()
        }
    }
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

    #[test]
    fn secrets_are_masked_everywhere() {
        let secrets = vec![("Sup3rS3cretValue".to_string(), "@@NCM_SECRET:redis_password@@".to_string())];
        let mut r = Response {
            ok: false,
            error: "x".into(),
            log: "AH00526: Invalid command 'Sup3rS3cretValue', perhaps misspelled".into(),
            data: json!({ "output": ["a Sup3rS3cretValue b"], "Sup3rS3cretValue": 1 }),
        };
        r.log = mask_with(&r.log, &secrets);
        mask_value(&mut r.data, &secrets);
        let text = serde_json::to_string(&r).unwrap();
        assert!(!text.contains("Sup3rS3cretValue"), "{text}");
        assert!(text.contains("@@NCM_SECRET:redis_password@@"));
    }

    #[test]
    fn excerpts_are_short() {
        let long = (0..50).map(|i| format!("line {i} {}", "x".repeat(400))).collect::<Vec<_>>().join("\n");
        let e = excerpt(&long);
        assert_eq!(e.lines().count(), 3);
        assert!(e.lines().all(|l| l.chars().count() <= 201));
    }
}
