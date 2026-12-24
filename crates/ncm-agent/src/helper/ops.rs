//! Further helper operations: containers, kernel values, logs, probes,
//! the updater, database dumps and the diagnostic report.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::{Read, Seek, SeekFrom};
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ncm_api::InstanceKind;
use ncm_core::logs::{Reading, Source, finish, summarize};
use ncm_core::protocol::{ComposeAction, InstanceRef};
use serde_json::{Value, json};

use super::exec::Run;
use super::{files, observe, perms, sys};
use crate::safe_fs;

const DOCKER: &str = "/usr/local/bin/docker";

/// `docker compose` in a project folder of the manager.
pub fn compose(project: &str, action: ComposeAction) -> Result<String, String> {
    let real = files::resolve(Path::new(project)).map_err(|e| e.to_string())?;
    let real_s = real.to_string_lossy().into_owned();
    if !ncm_core::protocol::valid_project(&real_s) || !real.join(files::PROJECT_MARKER).exists() || !real.join("compose.yaml").is_file() {
        return Err("path-refused".into());
    }
    // Compose runs as root and reads `compose.yaml` and `.env`: both must be
    // root's own files in a folder only root can change, and pass the guards.
    let root_only = |p: &Path, dir: bool| {
        use std::os::unix::fs::MetadataExt;
        std::fs::symlink_metadata(p)
            .is_ok_and(|m| m.uid() == 0 && m.mode() & 0o022 == 0 && if dir { m.is_dir() } else { m.file_type().is_file() })
    };
    let env = real.join(".env");
    if !root_only(&real, true) || !root_only(&real.join("compose.yaml"), false) || env.exists() && !root_only(&env, false) {
        return Err("path-refused: owner".into());
    }
    let yaml = std::fs::read_to_string(real.join("compose.yaml")).map_err(|e| e.to_string())?;
    ncm_core::config::guard::compose_yaml(&yaml).map_err(|e| format!("content-refused: {e}"))?;
    if let Ok(text) = std::fs::read_to_string(&env) {
        ncm_core::config::guard::compose_env(&text).map_err(|e| format!("content-refused: {e}"))?;
    }
    let file = format!("{real_s}/compose.yaml");
    let mut args = vec!["compose".to_string(), "-f".into(), file, "--project-directory".into(), real_s.clone()];
    match action {
        ComposeAction::Up => {
            args.extend(["up".into(), "-d".into(), "--quiet-pull".into(), "--wait".into(), "--wait-timeout".into(), "300".into()])
        }
        ComposeAction::UpServices => {
            let services = ncm_core::movepkg::compose_services(&yaml, &["mariadb", "redis"]);
            if services.is_empty() {
                return Err("compose-failed: no database".into());
            }
            args.extend(["up", "-d", "--quiet-pull", "--wait", "--wait-timeout", "300"].map(String::from));
            args.extend(services.into_iter().map(String::from));
        }
        ComposeAction::Down => args.push("down".into()),
        ComposeAction::Pull => args.push("pull".into()),
        ComposeAction::Restart => {
            args.extend(["up".into(), "-d".into(), "--force-recreate".into(), "--wait".into(), "--wait-timeout".into(), "300".into()])
        }
    }
    let out = Run::new(DOCKER, args).cwd(&real_s).timeout(900).run();
    if out.ok() {
        Ok(ncm_core::secrets::mask_and_tail(&out.text(), 2000))
    } else {
        Err(format!("compose-failed: {}", ncm_core::secrets::mask_and_tail(&out.text(), 1500)))
    }
}

/// Applies the manager's kernel values now (DSM applies the file at boot).
pub fn sysctl_apply() -> Result<String, String> {
    let text = std::fs::read_to_string(ncm_core::config::sysctl::FILE).unwrap_or_default();
    let body = ncm_core::config::blocks::extract(&text, "#").unwrap_or_default();
    let mut log = String::new();
    for (k, v) in ncm_core::config::sysctl::parse(&body) {
        if !ncm_core::config::sysctl::ALLOWED.contains(&k.as_str()) {
            continue;
        }
        let out = Run::new("/sbin/sysctl", ["-w".to_string(), format!("{k}={v}")]).timeout(10).run();
        log.push_str(&out.text());
    }
    Ok(log)
}

fn tail_lines(path: &Path, max_bytes: u64) -> Vec<String> {
    let Ok(mut f) = std::fs::File::open(path) else { return Vec::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(max_bytes);
    if f.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut buf = Vec::new();
    let _ = f.take(max_bytes).read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if start > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    lines
}

/// Seconds the clock of the NAS is ahead of UTC now. An entry from the
/// other side of a clock change is an hour off, which does no harm here.
pub(crate) fn clock_offset() -> i64 {
    let out = Run::new("/bin/date", ["+%z"]).timeout(5).run();
    let text = out.stdout.trim();
    let (Some(h), Some(m)) = (text.get(1..3).and_then(|t| t.parse::<i64>().ok()), text.get(3..5).and_then(|t| t.parse::<i64>().ok()))
    else {
        return 0;
    };
    let seconds = h * 3600 + m * 60;
    if text.starts_with('-') { -seconds } else { seconds }
}

/// Errors of all logs around one installation, grouped and masked.
pub fn logs(i: &InstanceRef, seen: std::collections::BTreeMap<String, u64>) -> Result<Value, String> {
    let mut groups = HashMap::new();
    let mut how = Reading { offset: clock_offset(), now: ncm_core::now(), seen, hosts: Vec::new() };
    let mut nc_log: Option<PathBuf> = None;
    if i.kind == InstanceKind::Native {
        let probe = observe::php_code(
            i,
            "$CONFIG=[];include 'config/config.php';echo \"\\n@@NCM@@\".json_encode(['f'=>$CONFIG['logfile']??(($CONFIG['datadirectory']??'').'/nextcloud.log'),'h'=>array_values($CONFIG['trusted_domains']??[])]);",
            30,
        );
        let found = probe.stdout.split_once("@@NCM@@").and_then(|(_, j)| serde_json::from_str::<Value>(j.trim()).ok()).unwrap_or_default();
        nc_log = found.get("f").and_then(Value::as_str).map(PathBuf::from);
        how.hosts = found
            .get("h")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(|h| h.split(':').next().unwrap_or(h).to_string()).collect())
            .unwrap_or_default();
    }
    if let Some(path) = nc_log.filter(|p| p.is_file()) {
        let lines = tail_lines(&path, 4 << 20);
        summarize(Source::Nextcloud, &lines.iter().map(String::as_str).collect::<Vec<_>>(), &how, &mut groups);
    } else if i.kind == InstanceKind::Docker {
        let out = Run::new(
            DOCKER,
            ["exec", "-u", "www-data", &i.container, "sh", "-c", "tail -n 5000 /var/www/html/data/nextcloud.log 2>/dev/null"],
        )
        .timeout(60)
        .run();
        summarize(Source::Nextcloud, &out.stdout.lines().collect::<Vec<_>>(), &how, &mut groups);
    }
    for (path, source) in
        [("/var/packages/WebStation/var/log/apache24_error_log", Source::Apache), ("/var/log/nginx/error.log", Source::Nginx)]
    {
        let lines = tail_lines(Path::new(path), 2 << 20);
        summarize(source, &lines.iter().map(String::as_str).collect::<Vec<_>>(), &how, &mut groups);
    }
    if !i.php.is_empty() {
        let fpm_log = format!("/var/log/php{}-fpm.log", i.php.replace('.', ""));
        let lines = tail_lines(Path::new(&fpm_log), 1 << 20);
        summarize(Source::PhpFpm, &lines.iter().map(String::as_str).collect::<Vec<_>>(), &how, &mut groups);
    }
    serde_json::to_value(finish(groups, 40)).map_err(|e| e.to_string())
}

/// Status code of `https://<fqdn><path>` on this NAS.
pub fn probe(fqdn: &str, path: &str) -> Result<Value, String> {
    let url = format!("https://{fqdn}{path}");
    let out = Run::new(
        "/usr/bin/curl",
        ["-k", "-s", "-o", "/dev/null", "-w", "%{http_code}", "--max-time", "20", "--resolve", &format!("{fqdn}:443:127.0.0.1"), &url],
    )
    .timeout(30)
    .run();
    let code: u16 = out.stdout.trim().parse().map_err(|_| "probe-failed".to_string())?;
    Ok(json!({ "status": code }))
}

/// Nextcloud's updater for the next version (native installations).
pub fn updater(i: &InstanceRef) -> Result<String, String> {
    if i.kind != InstanceKind::Native {
        return Err("updater-native-only".into());
    }
    let (uid, gid) = observe::owner(&i.path).ok_or("owner")?;
    let bin = ncm_core::config::php::php_binary(&i.php);
    let phar = format!("{}/updater/updater.phar", i.path);
    let out = Run::new(
        &bin,
        [
            "-d".to_string(),
            "memory_limit=1G".into(),
            "-d".into(),
            "apc.enable_cli=1".into(),
            phar,
            "--no-interaction".into(),
            "--no-backup".into(),
        ],
    )
    .cwd(&i.path)
    .user(uid, gid)
    .timeout(ncm_core::protocol::LONG_WORK_SECONDS)
    .run();
    let text = ncm_core::secrets::mask_and_shorten(&out.text(), 4000);
    if out.ok() { Ok(text) } else { Err(format!("updater-failed: {text}")) }
}

/// Dumps the database of an installation into `target_dir` (root only).
pub fn dump_database(i: &InstanceRef, target_dir: &str) -> Result<Value, String> {
    let dir = files::resolve(Path::new(target_dir)).map_err(|e| e.to_string())?;
    if !ncm_core::validate::valid_volume_path(&dir.to_string_lossy()) {
        return Err("path-refused".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Hold the folder open: the dump is created in it without following links.
    let dir_fd = safe_fs::open_dir_nofollow(&dir).map_err(|e| e.to_string())?;
    rustix::fs::fchmod(&dir_fd, rustix::fs::Mode::from_raw_mode(0o700)).map_err(|e| e.to_string())?;
    let (mut cmd, name) = dump_command(i)?;
    let file_name = format!("{name}-{}.sql", ncm_core::now());
    let file = dir.join(&file_name);
    let output = safe_fs::create_new_at(dir_fd.as_fd(), OsStr::new(&file_name), 0o600).map_err(|e| e.to_string())?;
    safe_fs::set_owner_mode(output.as_fd(), None, 0o600).map_err(|e| e.to_string())?;
    let dump = output.try_clone().map_err(|e| e.to_string())?;
    cmd.stdout(output).stderr(Stdio::piped());
    let result = cmd.output().map_err(|e| e.to_string())?;
    if !result.status.success() {
        let _ = rustix::fs::unlinkat(&dir_fd, file_name.as_str(), rustix::fs::AtFlags::empty());
        return Err(format!("dump-failed: {}", ncm_core::secrets::mask_and_shorten(&String::from_utf8_lossy(&result.stderr), 500)));
    }
    let size = dump.metadata().map(|m| m.len()).unwrap_or(0);
    Ok(json!({ "file": file.to_string_lossy(), "size": size }))
}

/// The dump program for an installation's database and the database's
/// name. The connection is read inside PHP and the password goes into the
/// environment; standard output and error are left to the caller.
pub fn dump_command(i: &InstanceRef) -> Result<(Command, String), String> {
    // Read the connection inside PHP; the password stays in this process.
    let code = "$CONFIG=[];include 'config/config.php';echo \"\\n@@NCM@@\".json_encode(['t'=>$CONFIG['dbtype']??'','h'=>$CONFIG['dbhost']??'','n'=>$CONFIG['dbname']??'','u'=>$CONFIG['dbuser']??'','p'=>$CONFIG['dbpassword']??'']);";
    let out = observe::php_code(i, code, 30);
    let c: Value = out.stdout.split_once("@@NCM@@").and_then(|(_, j)| serde_json::from_str(j.trim()).ok()).ok_or("db-config")?;
    let s = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    let (kind, host, name, user, password) = (s("t"), s("h"), s("n"), s("u"), s("p"));
    if !name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') || name.is_empty() {
        return Err("db-name".into());
    }
    let mut cmd = match kind.as_str() {
        "mysql" if i.kind == InstanceKind::Native => {
            let (socket, tcp) =
                if host.contains(":/") { (host.split_once(':').map(|x| x.1.to_string()), None) } else { (None, Some(host.clone())) };
            // A dump tool that matches: inside the database container, else MariaDB 10's.
            let container = socket.as_deref().and_then(container_for_socket);
            match container {
                Some(c) => {
                    let mut cmd = Command::new(DOCKER);
                    cmd.args([
                        "exec",
                        "-e",
                        "MYSQL_PWD",
                        &c,
                        "mariadb-dump",
                        "--single-transaction",
                        "--routines",
                        "--default-character-set=utf8mb4",
                        "-u",
                        &user,
                        &name,
                    ]);
                    cmd
                }
                None => {
                    let mut cmd = Command::new("/usr/local/mariadb10/bin/mysqldump");
                    cmd.args(["--single-transaction", "--routines", "--default-character-set=utf8mb4", "-u", &user]);
                    if let Some(sock) = &socket {
                        cmd.arg(format!("--socket={sock}"));
                    } else if let Some(h) = tcp {
                        let (hh, pp) = h.split_once(':').unwrap_or((&h, "3306"));
                        cmd.args(["-h", hh, "-P", pp]);
                    }
                    cmd.arg(&name);
                    cmd
                }
            }
        }
        "mysql" => {
            let db = sibling_container(&i.container, &["mariadb", "db", "mysql"]).ok_or("db-container")?;
            let mut cmd = Command::new(DOCKER);
            cmd.args(["exec", "-e", "MYSQL_PWD", &db, "mariadb-dump", "--single-transaction", "--routines", "-u", &user, &name]);
            cmd
        }
        "pgsql" => {
            let mut cmd = Command::new("pg_dump");
            let (hh, pp) = host.split_once(':').unwrap_or((&host, "5432"));
            cmd.args(["-h", hh, "-p", pp, "-U", &user, "-d", &name]).env("PGPASSWORD", &password);
            cmd
        }
        _ => return Err("db-kind".into()),
    };
    cmd.env("MYSQL_PWD", &password).stdin(Stdio::null());
    Ok((cmd, name))
}

/// The container that mounts the folder of a socket at `/run/mysqld`.
pub(crate) fn container_for_socket(socket: &str) -> Option<String> {
    let dir = Path::new(socket).parent()?.to_string_lossy().into_owned();
    let ps = Run::new(DOCKER, ["ps", "--format", "{{.Names}}"]).timeout(20).run();
    for name in ps.stdout.lines().map(str::trim).filter(|n| ncm_core::protocol::valid_container(n)) {
        let out = Run::new(DOCKER, ["inspect", "--format", "{{json .Mounts}}", name]).timeout(20).run();
        let mounts: Value = serde_json::from_str(out.stdout.trim()).unwrap_or(Value::Null);
        if mounts.as_array().is_some_and(|m| m.iter().any(|x| x.get("Source").and_then(Value::as_str) == Some(dir.as_str()))) {
            return Some(name.to_string());
        }
    }
    None
}

/// The running container of a service in the compose project of a folder.
pub(crate) fn project_container(project: &str, service: &str) -> Option<String> {
    let real = std::fs::canonicalize(project).ok()?;
    let ps = Run::new(
        DOCKER,
        [
            "ps",
            "--filter",
            &format!("label=com.docker.compose.project.working_dir={}", real.display()),
            "--filter",
            &format!("label=com.docker.compose.service={service}"),
            "--format",
            "{{.Names}}",
        ],
    )
    .timeout(20)
    .run();
    ps.stdout.lines().map(str::trim).find(|n| ncm_core::protocol::valid_container(n)).map(str::to_string)
}

/// The Nextcloud version inside an image, read without network, folders or
/// the image's own start script.
pub(crate) fn image_nextcloud(image: &str) -> Result<String, String> {
    let code = "require '/usr/src/nextcloud/version.php'; echo implode('.', $OC_Version);";
    let out = Run::new(DOCKER, ["run", "--rm", "--network", "none", "--entrypoint", "php", image, "-r", code]).timeout(600).run();
    let version = out.stdout.trim().to_string();
    if out.ok() && !version.is_empty() && version.len() < 32 && version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        Ok(version)
    } else {
        Err(format!("move-image-unreadable: {}", ncm_core::secrets::mask_and_tail(&out.text(), 300)))
    }
}

/// A container of the same compose project with one of the service names.
fn sibling_container(container: &str, services: &[&str]) -> Option<String> {
    let out =
        Run::new(DOCKER, ["inspect", "--format", "{{index .Config.Labels \"com.docker.compose.project\"}}", container]).timeout(20).run();
    let project = out.stdout.trim().to_string();
    if project.is_empty() {
        return None;
    }
    let ps = Run::new(
        DOCKER,
        [
            "ps",
            "--filter",
            &format!("label=com.docker.compose.project={project}"),
            "--format",
            "{{.Names}} {{.Label \"com.docker.compose.service\"}}",
        ],
    )
    .timeout(20)
    .run();
    ps.stdout.lines().find_map(|l| {
        let (name, service) = l.split_once(' ')?;
        services.contains(&service.trim()).then(|| name.to_string())
    })
}

/// The anonymized diagnostic report: the bundled script runs from a
/// root-owned copy and writes a tarball only if its final check is clean.
pub fn diagnostics(package: &str) -> Result<Value, String> {
    const SCRIPT: &str = include_str!("../../share/diagnostic-report.sh");
    let run_dir = Path::new(super::RUN_DIR);
    std::fs::create_dir_all(run_dir).map_err(|e| e.to_string())?;
    let script = run_dir.join("diagnostic-report.sh");
    files::write_file(&script, SCRIPT.as_bytes(), 0o700, 0, 0)?;
    let (pkg_uid, pkg_gid) = sys::user(&crate::state::account(package)).ok_or("package-user")?;
    let reports = PathBuf::from(format!("/var/packages/{package}/var/reports"));
    std::fs::create_dir_all(&reports).map_err(|e| e.to_string())?;
    // The package account owns the folder and may plant links in it: hold
    // the folder open, create the report exclusively in it and set owner
    // and mode on the open report, never by path.
    let reports_fd = safe_fs::open_dir_nofollow(&reports).map_err(|e| format!("reports: {e}"))?;
    let owner = rustix::fs::fstat(&reports_fd).map_err(|e| e.to_string())?.st_uid;
    if owner != pkg_uid && owner != 0 {
        return Err("path-refused".into());
    }
    let name = format!("diagnostic-report-{}.tar.gz", ncm_core::now());
    let report = safe_fs::create_new_at(reports_fd.as_fd(), OsStr::new(&name), 0o600).map_err(|e| e.to_string())?;
    let output = report.try_clone().map_err(|e| e.to_string())?;
    let result = Command::new("/bin/bash")
        .arg(&script)
        .env_clear()
        .env("PATH", "/usr/syno/sbin:/usr/syno/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin")
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&script);
    let log = ncm_core::secrets::mask_and_shorten(&String::from_utf8_lossy(&result.stderr), 3000);
    if !result.status.success() {
        let _ = rustix::fs::unlinkat(&reports_fd, name.as_str(), rustix::fs::AtFlags::empty());
        return Err(format!("report-not-verified: {log}"));
    }
    safe_fs::set_owner_mode(report.as_fd(), Some((pkg_uid, pkg_gid)), 0o600).map_err(|e| e.to_string())?;
    report.sync_all().map_err(|e| e.to_string())?;
    let size = report.metadata().map(|m| m.len()).unwrap_or(0);
    Ok(json!({ "file": name, "size": size, "verified": true, "log": log }))
}

/// Downloads a Nextcloud release, checks it and unpacks it into `webroot`.
pub fn fetch_nextcloud(webroot: &str, major: Option<u32>) -> Result<Value, String> {
    let target = files::resolve(Path::new(webroot)).map_err(|e| e.to_string())?;
    let target_s = target.to_string_lossy().into_owned();
    if !ncm_core::validate::valid_volume_path(&target_s) {
        return Err("path-refused".into());
    }
    if target.exists() && std::fs::read_dir(&target).map_err(|e| e.to_string())?.next().is_some() {
        return Err("webroot-not-empty".into());
    }
    let parent = target.parent().ok_or("path-refused")?.to_path_buf();
    let target_name = target.file_name().ok_or("path-refused")?.to_os_string();
    let name = major.map_or_else(|| "latest.tar.bz2".to_string(), |m| format!("latest-{m}.tar.bz2"));
    let base = std::env::var("NCM_RELEASE_BASE").unwrap_or_else(|_| "https://download.nextcloud.com/server/releases".into());
    std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    // Others may write to the parent folder: download and unpack in a fresh
    // folder of root's own (removed when dropped). Programs reach it through
    // this process's descriptor, so renaming the folder cannot redirect them.
    let work = safe_fs::PrivateDir::create(&parent, ".ncm-download-", 0o700, (0, 0)).map_err(|e| e.to_string())?;
    let work_path = work.fd_path();
    let archive = work_path.join(&name);
    let sum_file = work_path.join(format!("{name}.sha256"));
    for (url, file) in [(format!("{base}/{name}"), &archive), (format!("{base}/{name}.sha256"), &sum_file)] {
        let out = Run::new("/usr/bin/curl", ["-fsSL", "--proto", "=https", "--max-time", "1800", "-o", &file.to_string_lossy(), &url])
            .timeout(1900)
            .run();
        if !out.ok() {
            return Err(format!("download-failed: {}", out.text()));
        }
    }
    let expected =
        std::fs::read_to_string(&sum_file).unwrap_or_default().split_whitespace().next().unwrap_or_default().to_ascii_lowercase();
    let actual = super::hash_file(&archive).unwrap_or_default();
    if expected.len() != 64 || expected != actual {
        return Err("checksum-mismatch".into());
    }
    let out = Run::new("/bin/tar", ["-xjf", &archive.to_string_lossy(), "-C", &work_path.to_string_lossy()]).timeout(1800).run();
    if !out.ok() {
        return Err(format!("unpack-failed: {}", out.text()));
    }
    let flags = rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::DIRECTORY | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC;
    let unpacked = rustix::fs::openat(work.fd(), "nextcloud", flags, rustix::fs::Mode::empty()).map_err(|_| "unpack-failed")?;
    let occ = rustix::fs::statat(&unpacked, "occ", rustix::fs::AtFlags::SYMLINK_NOFOLLOW).map_err(|_| "unpack-failed")?;
    if rustix::fs::FileType::from_raw_mode(occ.st_mode) != rustix::fs::FileType::RegularFile {
        return Err("unpack-failed".into());
    }
    match rustix::fs::unlinkat(work.parent_fd(), target_name.as_os_str(), rustix::fs::AtFlags::REMOVEDIR) {
        Ok(()) | Err(rustix::io::Errno::NOENT) => {}
        Err(e) => return Err(e.to_string()),
    }
    work.rename_to_parent("nextcloud", &target_name).map_err(|e| e.to_string())?;
    drop(work);
    // The tree is held open: give it to `http` without following links.
    let (uid, gid) = sys::user("http").ok_or("no http user")?;
    perms::chown_tree(unpacked.as_fd(), &target, uid, gid).map_err(|e| format!("chown-failed: {e}"))?;
    Ok(json!({ "path": target_s, "sha256": actual }))
}

/// Sets a Nextcloud password through `OC_PASS`, not the command line.
pub fn set_user_password(i: &InstanceRef, user: &str, password: &str) -> Result<Value, String> {
    let out = match i.kind {
        InstanceKind::Native => {
            let (uid, gid) = observe::owner(&i.path).ok_or("owner")?;
            let bin = ncm_core::config::php::php_binary(&i.php);
            let mut run = Run::new(
                &bin,
                [
                    format!("{}/occ", i.path),
                    "--no-interaction".into(),
                    "user:resetpassword".into(),
                    "--password-from-env".into(),
                    user.to_string(),
                ],
            )
            .cwd(&i.path)
            .user(uid, gid)
            .timeout(120);
            run.env.push(("OC_PASS".into(), password.into()));
            run.run()
        }
        _ => {
            let mut run = Run::new(
                DOCKER,
                [
                    "exec",
                    "-e",
                    "OC_PASS",
                    "-u",
                    "www-data",
                    &i.container,
                    "php",
                    "occ",
                    "--no-interaction",
                    "user:resetpassword",
                    "--password-from-env",
                    user,
                ],
            )
            .timeout(120);
            run.env.push(("OC_PASS".into(), password.into()));
            run.run()
        }
    };
    if out.ok() { Ok(json!({})) } else { Err(format!("password-failed: {}", out.text())) }
}

/// Uploads the bundled PNG icon as favicon and icon.
pub fn set_favicon(i: &InstanceRef) -> Result<Value, String> {
    const ICON: &[u8] = include_bytes!("../../share/favicon.png");
    let (_, http_gid) = sys::user("http").ok_or("no http user")?;
    if i.kind != InstanceKind::Native {
        return Err("favicon-native-only".into());
    }
    // The shared temporary folder is writable by everyone: write only into
    // a fresh folder of root's own there (removed when dropped), readable
    // by `http` for `occ`.
    let dir = safe_fs::PrivateDir::create(Path::new("/var/services/tmp"), "ncm-favicon-", 0o750, (0, http_gid))
        .map_err(|e| format!("favicon-temp: {e}"))?;
    safe_fs::write_atomic_at(dir.fd(), OsStr::new("favicon.png"), ICON, 0o640, Some((0, http_gid)))
        .map_err(|e| format!("favicon-temp: {e}"))?;
    let p = dir.path().join("favicon.png").to_string_lossy().into_owned();
    let mut log = String::new();
    for key in ["favicon", "logo"] {
        let out = observe::occ(i, &["theming:config".into(), key.into(), p.clone()], 120);
        log.push_str(&out.text());
        if !out.ok() {
            return Err(format!("favicon-failed: {log}"));
        }
    }
    Ok(json!({ "log": log }))
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    /// The sanitizer embedded in the report script.
    fn sanitizer() -> String {
        const SCRIPT: &str = include_str!("../../share/diagnostic-report.sh");
        let start = SCRIPT.find("<<'PYEOF'\n").expect("sanitizer start") + "<<'PYEOF'\n".len();
        let end = SCRIPT[start..].find("\nPYEOF\n").expect("sanitizer end") + start;
        SCRIPT[start..end].to_string()
    }

    fn run(files: &[(&str, &str)]) -> (bool, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let (raw, clean, canary) = (dir.path().join("raw"), dir.path().join("clean"), dir.path().join("canary"));
        for d in [&raw, &clean, &canary] {
            std::fs::create_dir_all(d).unwrap();
        }
        for (name, text) in files {
            let p = raw.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let script = dir.path().join("sanitize.py");
        std::fs::write(&script, sanitizer()).unwrap();
        let out = Command::new("python3").arg("-I").arg(&script).arg(&raw).arg(&clean).arg(&canary).output().expect("python3");
        let mut all = String::new();
        for e in walk(&clean) {
            all.push_str(&std::fs::read_to_string(e).unwrap_or_default());
        }
        (out.status.success(), all, String::from_utf8_lossy(&out.stderr).into_owned())
    }

    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).unwrap().filter_map(Result::ok) {
            if e.path().is_dir() { out.extend(walk(&e.path())) } else { out.push(e.path()) }
        }
        out
    }

    /// Descriptions of reverse proxy rules and certificates are free text:
    /// a shortened name or a domain without its ending must not stop the
    /// report, and must not stay in it either.
    #[test]
    fn shortened_names_in_descriptions_are_replaced() {
        let proxy = r#"{"entries":[
 {"description":"Brandtes Talk","frontend":{"fqdn":"cloud.brandtest.de"}},
 {"description":"cloud.mxyz","frontend":{"fqdn":"cloud.mxyz.de"}},
 {"description":"BRANDTE-office","frontend":{"fqdn":"office.brandtest.de"}}]}"#;
        let cert = r#"{"abc":{"desc":"Cloud.Mxyz","services":[{"display_name":"Brandtes Talk","subscriber":"ReverseProxy"}]}}"#;
        let nginx = "server {\n    listen 443 ssl;\n    server_name cloud.brandtest.de ;\n    # brandtes\n}\n";
        let (ok, text, log) =
            run(&[("dsm/ReverseProxy.json", proxy), ("dsm/certificate-INFO.json", cert), ("nginx/server.ReverseProxy.conf", nginx)]);
        assert!(ok, "{log}");
        let low = text.to_lowercase();
        for raw in ["brandte", "mxyz"] {
            assert!(!low.contains(raw), "{raw} left in {text}");
        }
        assert!(text.contains("brand1 Talk") && text.contains("cloud.domain"), "{text}");
        assert!(log.contains("verification hits: 0"), "{log}");
    }
}
