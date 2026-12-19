//! Setting an installation up from a move package (the trial import).
//!
//! Every part is read from the encrypted package inside the helper:
//! secrets, `config.php`, the PHP profile and the dump never pass the agent.
//! Package content is treated as untrusted input: the same allowlists as
//! for the manager's own writes apply, the program archive is unpacked by
//! the import rules on directory handles, and nothing that exists on this
//! NAS is written over.

use std::ffi::OsStr;
use std::io::{self, Read};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::Path;
use std::process::{Command, Stdio};

use ncm_core::movepkg::{self, Contents, Inventory};
use ncm_core::protocol::{BlockFile, InstanceRef, ManagedFile, MoveImportPart};
use rustix::fs::{AtFlags, Mode, OFlags};
use serde_json::{Value, json};

use super::{files, movepkg as pkg, observe, sys, webstation};
use crate::safe_fs;

const DOCKER: &str = "/usr/local/bin/docker";

/// What an import made for one webroot; only the helper writes it, so a
/// later import may replace exactly that and nothing else.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ImportRecord {
    /// Device and inode of the webroot folder the import made.
    pub webroot_id: Option<(u64, u64)>,
    /// The PHP profile the import made.
    pub php_profile: Option<String>,
    /// Container and database name the dump went into.
    pub database: Option<(String, String)>,
}

fn records() -> std::collections::BTreeMap<String, ImportRecord> {
    std::fs::read(files::move_imports_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn record(webroot: &str, f: impl FnOnce(&mut ImportRecord)) -> Result<(), String> {
    let mut all = records();
    f(all.entry(webroot.to_string()).or_default());
    let bytes = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?;
    safe_fs::write_atomic(&files::move_imports_path(), &bytes, 0o600, Some((0, 0))).map_err(|e| e.to_string())
}

fn record_of(webroot: &str) -> ImportRecord {
    records().get(webroot).cloned().unwrap_or_default()
}

/// The package's configuration part (opened and checked against the
/// manifest).
pub fn contents(dir: BorrowedFd<'_>, passphrase: &str) -> Result<(movepkg::Manifest, Contents), String> {
    let manifest = pkg::read_manifest(dir)?;
    if let Some(problem) = movepkg::manifest_problem(&manifest) {
        return Err(problem.into());
    }
    let part = manifest.files.iter().find(|f| f.name == movepkg::CONFIG).cloned().ok_or("move-parts")?;
    let mut text = Vec::new();
    let (mut reader, tally) = pkg::open_part(dir, &part, passphrase)?;
    reader.by_ref().take(64 << 20).read_to_end(&mut text).map_err(|e| format!("move-part-damaged: {e}"))?;
    pkg::finish_part(reader, &tally, &part)?;
    let c: Contents = serde_json::from_slice(&text).map_err(|e| format!("move-part-damaged: {e}"))?;
    if c.manifest != manifest.core() {
        return Err("move-manifest-changed".into());
    }
    Ok((manifest, c))
}

/// The folders of the installation, from the stored target in the package.
pub struct Paths {
    pub webroot: String,
    pub project: String,
    pub data: String,
}

pub fn paths(c: &Contents) -> Result<Paths, String> {
    let p = c.profile.as_ref().ok_or("move-no-profile")?;
    let config = c.config_files.get("config.php").map_or("", String::as_str);
    let data = movepkg::php_config_string(config, "datadirectory").unwrap_or_default();
    // The webroot lies in a shared folder; the data folder may be one.
    let ok = |s: &str, parts: usize| ncm_core::validate::valid_managed_path(s) && s.split('/').count() >= parts;
    if !ok(&p.paths.webroot, 4) || !ok(&data, 3) || (!p.paths.project.is_empty() && !ncm_core::protocol::valid_project(&p.paths.project)) {
        return Err("path-refused".into());
    }
    Ok(Paths { webroot: p.paths.webroot.clone(), project: p.paths.project.clone(), data })
}

/// The package's content with its folders moved to where they are here.
fn moved(c: &Contents, map: &movepkg::PathMap) -> Result<Contents, String> {
    if map.is_empty() {
        return Ok(c.clone());
    }
    let text = serde_json::to_string(c).map_err(|e| e.to_string())?;
    serde_json::from_str(&movepkg::map_paths(&text, map)).map_err(|e| format!("move-path-map: {e}"))
}

/// Runs one part of the import.
pub fn import(dir: &str, passphrase: &str, part: MoveImportPart, map: &movepkg::PathMap) -> Result<Value, String> {
    let fd = pkg::open_package(dir)?;
    let (manifest, original) = contents(fd.as_fd(), passphrase)?;
    let c = moved(&original, map)?;
    let paths = paths(&c)?;
    let old_data = paths_data(&original);
    match part {
        MoveImportPart::Secrets => import_secrets(&c),
        MoveImportPart::Project => import_project(&c, &paths),
        MoveImportPart::PhpProfile => import_php_profile(&c, &manifest),
        MoveImportPart::PhpCli => import_php_cli(&c, &manifest),
        MoveImportPart::Blocks => import_blocks(&c),
        MoveImportPart::Program => import_program(fd.as_fd(), &manifest, passphrase, &paths),
        MoveImportPart::Config => import_config(&c, &paths),
        MoveImportPart::Database => import_database(fd.as_fd(), &manifest, passphrase, &paths, &manifest.php_version, &old_data),
        MoveImportPart::DataCheck => data_check(fd.as_fd(), &manifest, passphrase, &paths),
    }
}

fn paths_data(c: &Contents) -> String {
    movepkg::php_config_string(c.config_files.get("config.php").map_or("", String::as_str), "datadirectory").unwrap_or_default()
}

/// The manager's secrets: a secret of the same name with another value is
/// never written over (another installation of this NAS may use it).
fn import_secrets(c: &Contents) -> Result<Value, String> {
    for (name, value) in &c.secrets {
        if !ncm_core::config::secret::ALL.contains(&name.as_str()) {
            return Err(format!("content-refused: secret {name}"));
        }
        match files::secret(name) {
            Some(existing) if &existing != value => return Err(format!("move-secret-conflict: {name}")),
            Some(_) => {}
            None => files::set_secret(name, value).map_err(|e| e.to_string())?,
        }
    }
    Ok(json!({ "secrets": c.secrets.len() }))
}

fn project_file(rel: &str, project: &str) -> Option<ManagedFile> {
    let project = project.to_string();
    Some(match rel {
        "compose.yaml" => ManagedFile::Compose { project },
        ".env" => ManagedFile::ComposeEnv { project },
        "conf/mariadb.cnf" => ManagedFile::MariadbCnf { project },
        "conf/redis.conf" => ManagedFile::RedisConf { project },
        _ => return None,
    })
}

/// The manager's project files, through the same checks as its own
/// writes; a folder that holds a foreign project is refused.
fn import_project(c: &Contents, paths: &Paths) -> Result<Value, String> {
    if c.project_files.is_empty() {
        return Ok(json!({ "files": 0 }));
    }
    for (rel, text) in &c.project_files {
        let file = project_file(rel, &paths.project).ok_or_else(|| format!("content-refused: {rel}"))?;
        // Values become placeholders again; the write fills them in and checks.
        super::write_managed(&file, &files::mask(text), "move-import")?;
    }
    Ok(json!({ "files": c.project_files.len() }))
}

/// The PHP profile as Web Station had it, created anew under its name.
fn import_php_profile(c: &Contents, m: &movepkg::Manifest) -> Result<Value, String> {
    let mut profile = c.web_station.php_profile.clone();
    let name = profile.get("profile_name").and_then(Value::as_str).unwrap_or_default().to_string();
    if name.is_empty() || !profile.is_object() {
        return Err("move-no-php-profile".into());
    }
    let webroot = c.profile.as_ref().map(|p| p.paths.webroot.clone()).unwrap_or_default();
    let mut name = name;
    if let Some(existing) = webstation::php_profile_by_name(&name) {
        // Made by an earlier import of this installation: kept as it is.
        if record_of(&webroot).php_profile.as_deref() == Some(name.as_str()) {
            return Ok(json!({ "uuid": existing.get("uuid").cloned().unwrap_or(Value::Null), "name": name, "kept": true }));
        }
        // Another website here has a profile of that name: the imported one
        // gets a name of its own.
        let other = format!("{}-moved", name.chars().take(40).collect::<String>());
        if let Some(e) = webstation::php_profile_by_name(&other) {
            if record_of(&webroot).php_profile.as_deref() == Some(other.as_str()) {
                return Ok(json!({ "uuid": e.get("uuid").cloned().unwrap_or(Value::Null), "name": other, "kept": true }));
            }
            return Err(format!("move-profile-exists: {name}"));
        }
        name = other;
        profile["profile_name"] = json!(name);
    }
    // Fields Web Station sets itself on a new profile.
    if let Some(o) = profile.as_object_mut() {
        for k in ["uuid", "error", "user", "group", "default_profile", "enable"] {
            o.remove(k);
        }
    }
    let backend = webstation::php_backend(&m.php_version).ok_or("php-missing")?;
    profile["backend"] = json!(backend);
    // Secrets (a Redis password in the session path) become placeholders,
    // then the usual write fills them in after the allowlist.
    let masked: Value = serde_json::from_str(&files::mask(&profile.to_string())).map_err(|e| e.to_string())?;
    let answer = super::web_station(ncm_core::protocol::WebStation::PhpProfile { profile: masked, managed: Vec::new() }, "move-import")?;
    if !webroot.is_empty() {
        record(&webroot, |r| r.php_profile = Some(name.clone()))?;
    }
    Ok(json!({ "uuid": answer.get("uuid").cloned().unwrap_or(Value::Null), "name": name }))
}

fn import_php_cli(c: &Contents, m: &movepkg::Manifest) -> Result<Value, String> {
    let Some(text) = &c.php_cli_ini else { return Ok(json!({ "written": false })) };
    let file = ManagedFile::PhpCliIni { php: m.php_version.clone() };
    ncm_core::config::guard::managed_file(&file, &files::mask(text)).map_err(|e| format!("content-refused: {}", e.0))?;
    super::write_managed(&file, &files::mask(text), "move-import")?;
    Ok(json!({ "written": true }))
}

/// The manager's blocks this installation needs. `redis_block_here` says
/// whether the Redis package here already has one (another installation
/// uses it): that one stays.
fn wanted_block(name: &str, p: Option<&ncm_api::Profile>, redis_block_here: bool) -> Option<BlockFile> {
    match name {
        "apache_user_conf" if p.is_none_or(|p| p.runtime.web_server == ncm_api::WebServer::Apache) => Some(BlockFile::ApacheUserConf),
        "sysctl" => Some(BlockFile::Sysctl),
        "redis_package_conf" if p.is_some_and(|p| p.cache.kind == ncm_api::CacheKind::RedisPackage) && !redis_block_here => {
            Some(BlockFile::RedisPackageConf)
        }
        _ => None,
    }
}

fn import_blocks(c: &Contents) -> Result<Value, String> {
    let redis_block_here = !files::read_block(BlockFile::RedisPackageConf).trim().is_empty();
    let mut written = 0;
    for (name, body) in &c.blocks {
        let Some(file) = wanted_block(name, c.profile.as_ref(), redis_block_here) else { continue };
        let body = files::mask(body);
        ncm_core::config::guard::block_file(file, &body).map_err(|e| format!("content-refused: {}", e.0))?;
        let answer = super::write_block(file, &body, "move-import")?;
        // The package reads its configuration only when it starts.
        if file == BlockFile::RedisPackageConf && answer.get("changed").and_then(Value::as_bool) == Some(true) {
            super::redis::restart_package()?;
        }
        written += 1;
    }
    Ok(json!({ "blocks": written }))
}

fn http_owner() -> Result<(u32, u32), String> {
    sys::user("http").ok_or_else(|| "no-http-user".to_string())
}

/// Opens the folder `rel` below `root`, making missing folders (0750,
/// root and the group `gid` when given).
fn folder_beneath(root: BorrowedFd<'_>, rel: &str, gid: Option<u32>) -> io::Result<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut current = rustix::fs::openat(root, ".", flags, Mode::empty())?;
    for part in rel.split('/').filter(|p| !p.is_empty()) {
        if part == "." || part == ".." {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "path"));
        }
        let made = match rustix::fs::mkdirat(&current, part, Mode::from_raw_mode(0o750)) {
            Ok(()) => true,
            Err(rustix::io::Errno::EXIST) => false,
            Err(e) => return Err(e.into()),
        };
        current = rustix::fs::openat(&current, part, flags, Mode::empty())?;
        if made && let Some(g) = gid {
            safe_fs::set_owner_mode(current.as_fd(), Some((0, g)), 0o750)?;
        }
    }
    Ok(current)
}

/// Unpacks a program archive below the open, empty folder `root` by the
/// import rules: regular files, folders and relative links that stay
/// inside; anything else stops the import.
pub fn extract_program<R: Read>(root: BorrowedFd<'_>, reader: R, gid: Option<u32>) -> Result<(pkg::ArchiveCount, R), String> {
    let mut count = pkg::ArchiveCount::default();
    let mut archive = tar::Archive::new(reader);
    for entry in archive.entries().map_err(|e| format!("move-part-damaged: {e}"))? {
        let mut entry = entry.map_err(|e| format!("move-part-damaged: {e}"))?;
        let path = entry.path().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
        let kind = entry.header().entry_type();
        let mode = entry.header().mode().unwrap_or(0o644) & 0o755;
        let (parent, name) = path.trim_end_matches('/').rsplit_once('/').unwrap_or(("", path.trim_end_matches('/')));
        match kind {
            tar::EntryType::Directory if movepkg::program_entry(path.trim_end_matches('/'), true) => {
                let d = folder_beneath(root, path.trim_end_matches('/'), gid).map_err(|e| format!("{path}: {e}"))?;
                if let Some(g) = gid {
                    // The archive's mode, as the old NAS had it (root and the web server's group).
                    safe_fs::set_owner_mode(d.as_fd(), Some((0, g)), (mode & 0o775) | 0o700).map_err(|e| format!("{path}: {e}"))?;
                }
            }
            tar::EntryType::Regular if movepkg::program_entry(&path, false) => {
                let dir = folder_beneath(root, parent, gid).map_err(|e| format!("{path}: {e}"))?;
                let mut file = safe_fs::create_new_at(dir.as_fd(), OsStr::new(name), mode | 0o400).map_err(|e| format!("{path}: {e}"))?;
                if let Some(g) = gid {
                    safe_fs::set_owner_mode(file.as_fd(), Some((0, g)), mode | 0o400).map_err(|e| format!("{path}: {e}"))?;
                }
                let n = io::copy(&mut entry, &mut file).map_err(|e| format!("{path}: {e}"))?;
                count.files += 1;
                count.bytes += n;
            }
            tar::EntryType::Symlink => {
                let target = entry.link_name().ok().flatten().map(|t| t.to_string_lossy().into_owned()).unwrap_or_default();
                if !movepkg::program_entry(&path, false) || !movepkg::link_inside(&path, &target) {
                    return Err(format!("move-program-refused: {path}"));
                }
                let dir = folder_beneath(root, parent, gid).map_err(|e| format!("{path}: {e}"))?;
                rustix::fs::symlinkat(target.as_str(), &dir, name).map_err(|e| format!("{path}: {e}"))?;
                count.links += 1;
            }
            _ => return Err(format!("move-program-refused: {path}")),
        }
    }
    Ok((count, archive.into_inner()))
}

/// Unpacks the program into the webroot, which must not exist yet (or be
/// an empty folder); its parent must exist.
fn import_program(dir: BorrowedFd<'_>, m: &movepkg::Manifest, passphrase: &str, paths: &Paths) -> Result<Value, String> {
    let (parent, name) = paths.webroot.rsplit_once('/').ok_or("path-refused")?;
    let parent_real = std::fs::canonicalize(parent).map_err(|e| format!("move-webroot-parent: {e}"))?;
    if !ncm_core::validate::valid_managed_path(&parent_real.to_string_lossy()) {
        return Err("path-refused".into());
    }
    let parent_fd = safe_fs::open_dir_nofollow(&parent_real).map_err(|e| e.to_string())?;
    match rustix::fs::mkdirat(&parent_fd, name, Mode::from_raw_mode(0o750)) {
        Ok(()) => {}
        Err(rustix::io::Errno::EXIST) => {
            let existing = rustix::fs::openat(
                &parent_fd,
                name,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(|_| "move-webroot-exists".to_string())?;
            let id = rustix::fs::fstat(&existing).map(|st| safe_fs::file_id(&st)).map_err(|e| e.to_string())?;
            let mut d = rustix::fs::Dir::read_from(&existing).map_err(|e| e.to_string())?;
            let empty =
                std::iter::from_fn(|| d.read()).filter_map(Result::ok).all(|e| [&b"."[..], b".."].contains(&e.file_name().to_bytes()));
            if !empty {
                // Only the program an earlier import put here is replaced.
                if record_of(&paths.webroot).webroot_id != Some(id) {
                    return Err("move-webroot-exists".into());
                }
                drop(existing);
                let cname = std::ffi::CString::new(name).map_err(|e| e.to_string())?;
                safe_fs::remove_tree_at(parent_fd.as_fd(), &cname, 0).map_err(|e| e.to_string())?;
                rustix::fs::mkdirat(&parent_fd, name, Mode::from_raw_mode(0o750)).map_err(|e| e.to_string())?;
            }
        }
        Err(e) => return Err(e.to_string()),
    }
    let root = rustix::fs::openat(&parent_fd, name, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty())
        .map_err(|e| e.to_string())?;
    let (_, gid) = http_owner()?;
    safe_fs::set_owner_mode(root.as_fd(), Some((0, gid)), 0o750).map_err(|e| e.to_string())?;
    let id = rustix::fs::fstat(&root).map(|st| safe_fs::file_id(&st)).map_err(|e| e.to_string())?;
    record(&paths.webroot, |r| r.webroot_id = Some(id))?;
    let part = m.files.iter().find(|f| f.name == movepkg::PROGRAM).cloned().ok_or("move-parts")?;
    let (reader, tally) = pkg::open_part(dir, &part, passphrase)?;
    let (count, rest) = extract_program(root.as_fd(), reader, Some(gid))?;
    pkg::finish_part(rest, &tally, &part)?;
    Ok(json!({ "files": count.files, "bytes": count.bytes, "links": count.links }))
}

/// `config/*.php` into the webroot, owned by `http` like Nextcloud's own.
fn import_config(c: &Contents, paths: &Paths) -> Result<Value, String> {
    let root = safe_fs::open_dir_nofollow(Path::new(&paths.webroot)).map_err(|e| e.to_string())?;
    if !root_has(&root, "occ") {
        return Err("move-program-missing".into());
    }
    let config = folder_beneath(root.as_fd(), "config", None).map_err(|e| e.to_string())?;
    let owner = http_owner()?;
    safe_fs::set_owner_mode(config.as_fd(), Some(owner), 0o750).map_err(|e| e.to_string())?;
    for (name, text) in &c.config_files {
        if !movepkg::config_file_name(name) {
            return Err(format!("content-refused: {name}"));
        }
        safe_fs::write_atomic_at(config.as_fd(), OsStr::new(name), text.as_bytes(), 0o640, Some(owner)).map_err(|e| e.to_string())?;
    }
    Ok(json!({ "files": c.config_files.len() }))
}

fn root_has(root: &OwnedFd, name: &str) -> bool {
    rustix::fs::statat(root, name, AtFlags::SYMLINK_NOFOLLOW)
        .is_ok_and(|st| rustix::fs::FileType::from_raw_mode(st.st_mode) == rustix::fs::FileType::RegularFile)
}

/// The dump into the empty database of the manager's container, read
/// straight from the encrypted part.
fn import_database(
    dir: BorrowedFd<'_>,
    m: &movepkg::Manifest,
    passphrase: &str,
    paths: &Paths,
    php: &str,
    old_data: &str,
) -> Result<Value, String> {
    let instance =
        InstanceRef { kind: ncm_api::InstanceKind::Native, path: paths.webroot.clone(), container: String::new(), php: php.to_string() };
    let code = "$CONFIG=[];include 'config/config.php';echo \"\\n@@NCM@@\".json_encode(['t'=>$CONFIG['dbtype']??'','h'=>$CONFIG['dbhost']??'','n'=>$CONFIG['dbname']??'','u'=>$CONFIG['dbuser']??'','p'=>$CONFIG['dbpassword']??'']);";
    let out = observe::php_code(&instance, code, 30);
    let c: Value = out.stdout.split_once("@@NCM@@").and_then(|(_, j)| serde_json::from_str(j.trim()).ok()).ok_or("db-config")?;
    let s = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    let (kind, host, name, user, password) = (s("t"), s("h"), s("n"), s("u"), s("p"));
    if kind != "mysql" || name.is_empty() || !name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return Err("move-database-kind".into());
    }
    let socket = host.split_once(':').map(|x| x.1.to_string()).filter(|s| s.starts_with('/')).ok_or("move-database-socket")?;
    let container = super::ops::container_for_socket(&socket).ok_or("db-container")?;
    // The container may still be starting.
    let count_tables = || {
        Command::new(DOCKER)
            .args(["exec", "-e", "MYSQL_PWD", &container, "mariadb", "-N", "-u", &user, &name, "-e"])
            .arg("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE()")
            .env("MYSQL_PWD", &password)
            .stdin(Stdio::null())
            .output()
    };
    let mut tables = None;
    for _ in 0..60 {
        if let Ok(o) = count_tables()
            && o.status.success()
        {
            tables = String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok();
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
    match tables {
        None => return Err("move-database-unreachable".into()),
        Some(n) if n > 0 => {
            // Only a database an earlier import filled is emptied again.
            if record_of(&paths.webroot).database != Some((container.clone(), name.clone())) {
                return Err("move-database-not-empty".into());
            }
            let root_pw = files::secret(ncm_core::config::secret::DB_ROOT).ok_or("secret-missing: db_root_password")?;
            let sql = format!("DROP DATABASE `{name}`; CREATE DATABASE `{name}` CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci;");
            let o = Command::new(DOCKER)
                .args(["exec", "-e", "MYSQL_PWD", &container, "mariadb", "-u", "root", "-e", &sql])
                .env("MYSQL_PWD", &root_pw)
                .stdin(Stdio::null())
                .output()
                .map_err(|e| e.to_string())?;
            if !o.status.success() {
                return Err(format!(
                    "move-database-empty: {}",
                    ncm_core::secrets::mask_and_shorten(&files::mask(&String::from_utf8_lossy(&o.stderr)), 300)
                ));
            }
        }
        Some(_) => {}
    }
    record(&paths.webroot, |r| r.database = Some((container.clone(), name.clone())))?;
    let part = m.files.iter().find(|f| f.name == movepkg::DATABASE).cloned().ok_or("move-parts")?;
    let (mut reader, tally) = pkg::open_part(dir, &part, passphrase)?;
    let mut child = Command::new(DOCKER)
        .args(["exec", "-i", "-e", "MYSQL_PWD", &container, "mariadb", "--default-character-set=utf8mb4", "-u", &user, &name])
        .env("MYSQL_PWD", &password)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().ok_or("db-stdin")?;
    let copied = io::copy(&mut reader, &mut stdin);
    drop(stdin);
    let result = child.wait_with_output().map_err(|e| e.to_string())?;
    let n = copied.map_err(|e| format!("move-part-damaged: {e}"))?;
    pkg::finish_part(reader, &tally, &part)?;
    if !result.status.success() {
        return Err(format!(
            "move-database-import: {}",
            ncm_core::secrets::mask_and_shorten(&files::mask(&String::from_utf8_lossy(&result.stderr)), 500)
        ));
    }
    // Another data folder here: Nextcloud names its storage after the folder.
    let mut storage = false;
    if !old_data.is_empty() && old_data.trim_end_matches('/') != paths.data.trim_end_matches('/') {
        let config = std::fs::read_to_string(format!("{}/config/config.php", paths.webroot)).unwrap_or_default();
        let prefix = movepkg::php_config_string(&config, "dbtableprefix").unwrap_or_else(|| "oc_".into());
        if !prefix.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
            return Err("move-database-prefix".into());
        }
        let sql = movepkg::storage_rename_sql(&prefix, old_data, &paths.data);
        let mut child = Command::new(DOCKER)
            .args(["exec", "-i", "-e", "MYSQL_PWD", &container, "mariadb", "-u", &user, &name])
            .env("MYSQL_PWD", &password)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            std::io::Write::write_all(&mut stdin, sql.as_bytes()).map_err(|e| e.to_string())?;
        }
        let o = child.wait_with_output().map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(format!(
                "move-database-storage: {}",
                ncm_core::secrets::mask_and_shorten(&files::mask(&String::from_utf8_lossy(&o.stderr)), 300)
            ));
        }
        storage = true;
    }
    Ok(json!({ "bytes": n, "storage_renamed": storage }))
}

/// Compares the data folder on this NAS with the package's inventory:
/// counts per folder and the samples' checksums; answers counts only.
fn data_check(dir: BorrowedFd<'_>, m: &movepkg::Manifest, passphrase: &str, paths: &Paths) -> Result<Value, String> {
    let part = m.files.iter().find(|f| f.name == movepkg::INVENTORY).cloned().ok_or("move-parts")?;
    let (mut reader, tally) = pkg::open_part(dir, &part, passphrase)?;
    let mut text = Vec::new();
    reader.by_ref().take(256 << 20).read_to_end(&mut text).map_err(|e| format!("move-part-damaged: {e}"))?;
    pkg::finish_part(reader, &tally, &part)?;
    let expected: Inventory = serde_json::from_slice(&text).map_err(|e| format!("move-part-damaged: {e}"))?;
    let Ok(data) = safe_fs::open_dir_nofollow(Path::new(&paths.data)) else {
        return Ok(json!({ "present": false }));
    };
    let found = pkg::inventory(data.as_fd())?;
    let comparison = movepkg::compare_inventory(&expected, &found, |path| {
        let mut file = safe_fs::open_beneath(data.as_fd(), path).ok()?;
        let mut hasher = <sha2::Sha256 as sha2::Digest>::new();
        io::copy(&mut file, &mut hasher).ok()?;
        Some(hex::encode(sha2::Digest::finalize(hasher)))
    });
    serde_json::to_value(comparison).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_unpacked_by_the_rules() {
        let src = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(src.path().join("apps/x")).unwrap();
        std::fs::write(src.path().join("index.php"), "<?php").unwrap();
        std::fs::write(src.path().join("apps/x/a.js.license"), "MIT").unwrap();
        std::os::unix::fs::symlink("a.js.license", src.path().join("apps/x/a.js.map.license")).unwrap();
        let fd = safe_fs::open_dir_nofollow(src.path()).unwrap();
        let mut archive = Vec::new();
        pkg::write_program(fd.as_fd(), None, &mut archive).unwrap();
        let dst = tempfile::tempdir().unwrap();
        let root = safe_fs::open_dir_nofollow(dst.path()).unwrap();
        let (count, _) = extract_program(root.as_fd(), archive.as_slice(), None).unwrap();
        assert_eq!((count.files, count.links), (2, 1));
        assert_eq!(std::fs::read_to_string(dst.path().join("apps/x/a.js.map.license")).unwrap(), "MIT");
        assert_eq!(std::fs::read_link(dst.path().join("apps/x/a.js.map.license")).unwrap().to_string_lossy(), "a.js.license");
        // Unpacking again over existing files is refused, nothing is written over.
        let root = safe_fs::open_dir_nofollow(dst.path()).unwrap();
        assert!(extract_program(root.as_fd(), archive.as_slice(), None).is_err());
    }

    #[test]
    fn only_the_blocks_the_installation_needs() {
        let mut p = ncm_api::Profile::default();
        assert_eq!(wanted_block("apache_user_conf", Some(&p), false), Some(BlockFile::ApacheUserConf));
        assert_eq!(wanted_block("redis_package_conf", Some(&p), false), None);
        assert_eq!(wanted_block("mariadb10_cnf", Some(&p), false), None);
        p.runtime.web_server = ncm_api::WebServer::Nginx;
        p.cache.kind = ncm_api::CacheKind::RedisPackage;
        assert_eq!(wanted_block("apache_user_conf", Some(&p), false), None);
        assert_eq!(wanted_block("sysctl", Some(&p), false), Some(BlockFile::Sysctl));
        assert_eq!(wanted_block("redis_package_conf", Some(&p), false), Some(BlockFile::RedisPackageConf));
        assert_eq!(wanted_block("redis_package_conf", Some(&p), true), None);
    }

    fn evil(path: &str, kind: tar::EntryType, link: Option<&str>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(kind);
        h.set_size(0);
        h.set_mode(0o644);
        // Raw path bytes: the builder would refuse `..` itself.
        h.as_gnu_mut().unwrap().name[..path.len()].copy_from_slice(path.as_bytes());
        if let Some(l) = link {
            h.set_link_name(l).unwrap();
        }
        h.set_cksum();
        out.extend_from_slice(h.as_bytes());
        out.extend_from_slice(&[0u8; 1024]);
        out
    }

    #[test]
    fn hostile_entries_stop_the_import() {
        for archive in [
            evil("../outside", tar::EntryType::Regular, None),
            evil("apps/link", tar::EntryType::Symlink, Some("/etc/shadow")),
            evil("apps/link", tar::EntryType::Symlink, Some("../../../x")),
            evil("dev", tar::EntryType::Char, None),
            evil("config/config.php", tar::EntryType::Regular, None),
            evil("apps/hard", tar::EntryType::Link, Some("index.php")),
        ] {
            let dst = tempfile::tempdir().unwrap();
            let root = safe_fs::open_dir_nofollow(dst.path()).unwrap();
            assert!(extract_program(root.as_fd(), archive.as_slice(), None).is_err());
            assert!(!dst.path().parent().unwrap().join("outside").exists());
        }
        // A link planted in a folder of the webroot is not followed.
        let dst = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(other.path(), dst.path().join("apps")).unwrap();
        let mut archive = Vec::new();
        let src = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(src.path().join("apps")).unwrap();
        std::fs::write(src.path().join("apps/f"), "x").unwrap();
        pkg::write_program(safe_fs::open_dir_nofollow(src.path()).unwrap().as_fd(), None, &mut archive).unwrap();
        let root = safe_fs::open_dir_nofollow(dst.path()).unwrap();
        assert!(extract_program(root.as_fd(), archive.as_slice(), None).is_err());
        assert!(!other.path().join("f").exists());
    }
}
