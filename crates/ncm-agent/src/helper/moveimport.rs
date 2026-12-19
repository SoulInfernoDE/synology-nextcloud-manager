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
    /// Trial (`true`) or final state; unknown for imports before 0.6.2.
    #[serde(default)]
    pub trial: Option<bool>,
    /// The data folder, which nothing here ever removes.
    #[serde(default)]
    pub data: String,
    /// The manager's project folder, if this import was the first to put a
    /// project there.
    #[serde(default)]
    pub project: Option<String>,
    /// The database folder of that project: path, device and inode.
    #[serde(default)]
    pub database_dir: Option<(String, (u64, u64))>,
    /// A container installation (found by its project folder).
    #[serde(default)]
    pub docker: bool,
    /// PHP version of a native installation.
    #[serde(default)]
    pub php: String,
    /// Being removed: a stopped removal goes on.
    #[serde(default)]
    pub discarding: bool,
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

fn forget(webroot: &str) -> Result<(), String> {
    let mut all = records();
    all.remove(webroot);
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
    let data = pkg::data_folder(c);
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
    let mut new: Contents = serde_json::from_str(&movepkg::map_paths(&text, map)).map_err(|e| format!("move-path-map: {e}"))?;
    // Project and containers are named after the folder.
    if let (Some(before), Some(after)) = (&c.profile, &new.profile)
        && let Some(compose) = new.project_files.get_mut("compose.yaml")
    {
        let name = ncm_core::config::compose::project_name;
        *compose = movepkg::rename_project(compose, &name(before), &name(after));
    }
    Ok(new)
}

fn is_docker(c: &Contents) -> bool {
    c.profile.as_ref().is_some_and(|p| p.runtime.kind == ncm_api::RuntimeKind::Docker)
}

/// Who owns an unpacked installation: root with the web server's group
/// natively (`config/` belongs to `http`), the image's `www-data` in
/// containers.
struct Owners {
    program: (u32, u32),
    config: (u32, u32),
}

fn owners(docker: bool) -> Result<Owners, String> {
    if docker {
        let www = ncm_core::config::compose::WWW_DATA_UID;
        return Ok(Owners { program: (www, www), config: (www, www) });
    }
    let http = http_owner()?;
    Ok(Owners { program: (0, http.1), config: http })
}

/// Runs one part of the import.
pub fn import(
    dir: &str,
    passphrase: &str,
    part: MoveImportPart,
    map: &movepkg::PathMap,
    database_root_password: &str,
) -> Result<Value, String> {
    let fd = pkg::open_package(dir)?;
    let (manifest, original) = contents(fd.as_fd(), passphrase)?;
    let c = moved(&original, map)?;
    let paths = paths(&c)?;
    // Containers see their data folder under the same path everywhere.
    let docker = is_docker(&c);
    let old_data = if docker { String::new() } else { pkg::data_folder(&original) };
    if !matches!(part, MoveImportPart::DataCheck | MoveImportPart::AppImage | MoveImportPart::Leftovers) {
        not_over_a_live_one(&paths.webroot)?;
    }
    if matches!(part, MoveImportPart::Project | MoveImportPart::PhpProfile | MoveImportPart::Program) {
        // From the first thing made on, so a stopped import can be discarded.
        let trial = manifest.kind == movepkg::PackageKind::Trial;
        record(&paths.webroot, |r| {
            if r.trial.is_none() && trial {
                r.trial = Some(true);
            }
            r.data.clone_from(&paths.data);
            r.docker = docker;
            r.php.clone_from(&manifest.php_version);
        })?;
    }
    match part {
        MoveImportPart::Secrets => import_secrets(&c),
        MoveImportPart::Project => import_project(&c, &paths),
        MoveImportPart::PhpProfile => import_php_profile(&c, &manifest),
        MoveImportPart::PhpCli => import_php_cli(&c, &manifest),
        MoveImportPart::Blocks => import_blocks(&c),
        MoveImportPart::Program => import_program(fd.as_fd(), &manifest, passphrase, &paths, docker),
        MoveImportPart::Config => import_config(&c, &paths, docker, manifest.kind == movepkg::PackageKind::Trial),
        MoveImportPart::Leftovers => leftovers(&manifest.php_version, &paths.webroot, docker, map),
        MoveImportPart::AppImage => app_image(&c, &manifest),
        MoveImportPart::Database => {
            note_database_dir(&c, &paths)?;
            import_database(fd.as_fd(), &manifest, passphrase, &paths, &old_data, database_root_password, docker.then_some(&c))
        }
        MoveImportPart::DataCheck => data_check(fd.as_fd(), &manifest, passphrase, &paths),
    }
}

/// Whether an installation is in use: set up by an import, not as a trial,
/// and not in maintenance mode. A final state that stopped halfway is still
/// in maintenance mode, as it left the old NAS.
fn in_use(r: &ImportRecord, config: &str) -> bool {
    r.webroot_id.is_some() && r.trial != Some(true) && !config.is_empty() && !movepkg::php_config_true(config, "maintenance")
}

/// An import replaces what an earlier one made, but never an installation
/// people work with by now.
fn not_over_a_live_one(webroot: &str) -> Result<(), String> {
    let config = std::fs::read_to_string(format!("{webroot}/config/config.php")).unwrap_or_default();
    if in_use(&record_of(webroot), &config) { Err("move-installation-live".into()) } else { Ok(()) }
}

/// Trial imports on record that made something, for the agent.
pub fn imports() -> Value {
    let list: Vec<Value> = records().iter().filter_map(|(webroot, r)| unfinished_entry(webroot, r)).collect();
    json!({ "imports": list })
}

fn unfinished_entry(webroot: &str, r: &ImportRecord) -> Option<Value> {
    let made = r.webroot_id.is_some() || r.php_profile.is_some() || r.project.is_some() || r.database.is_some();
    let path = if r.docker { r.project.clone()? } else { webroot.to_string() };
    (r.trial == Some(true) && made).then(|| json!({ "path": path, "kind": if r.docker { "docker" } else { "native" }, "php": r.php }))
}

/// What in the database still names folders of the old NAS: shown, never
/// changed.
fn leftovers(php: &str, webroot: &str, docker: bool, map: &movepkg::PathMap) -> Result<Value, String> {
    if docker {
        // Containers see their folders under the same paths as before.
        return Ok(json!({ "external": [], "settings": [] }));
    }
    let (db, _) = native_database(php, webroot)?;
    let config = std::fs::read_to_string(format!("{webroot}/config/config.php")).unwrap_or_default();
    let prefix = movepkg::php_config_string(&config, "dbtableprefix").unwrap_or_else(|| "oc_".into());
    if !prefix.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return Err("move-database-prefix".into());
    }
    let ask = |sql: &str| db.sql(&db.user, &db.password, &["-N", &db.name], sql);
    // The app for external storages makes its tables when it is first used.
    let external = ask(&format!(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name IN ('{prefix}external_mounts', '{prefix}external_config');\n"
    ))?;
    let from: Vec<&str> = map.keys().map(String::as_str).collect();
    let sql = movepkg::leftovers_sql(&prefix, &from, external.trim() == "2");
    let rows = if sql.is_empty() { String::new() } else { ask(&sql)? };
    Ok(parse_leftovers(&rows, |p| Path::new(p).is_dir()))
}

fn parse_leftovers(rows: &str, here: impl Fn(&str) -> bool) -> Value {
    let (mut external, mut settings) = (Vec::new(), Vec::new());
    for row in rows.lines() {
        match row.split('\t').collect::<Vec<_>>().as_slice() {
            // A folder that is here under the same path needs nothing.
            ["E", mount, path] if !here(path) => external.push(json!({ "mount": mount, "path": path })),
            [mark @ ("A" | "P"), app, key, count] => settings.push(json!({
                "app": app, "key": key, "accounts": *mark == "P", "count": count.parse::<u64>().unwrap_or(0),
            })),
            _ => {}
        }
    }
    json!({ "external": external, "settings": settings })
}

/// Compares the Nextcloud in the app image with the package's before the
/// app starts: an older image would not start, a newer one updates itself.
fn app_image(c: &Contents, m: &movepkg::Manifest) -> Result<Value, String> {
    let compose = c.project_files.get("compose.yaml").ok_or("move-docker-foreign")?;
    let image = movepkg::compose_app_image(compose).ok_or("move-docker-foreign")?;
    let found = super::ops::image_nextcloud(&image)?;
    match movepkg::image_version(&found, &m.nextcloud_version) {
        Some(movepkg::ImageVersion::Same) => Ok(json!({ "version": found, "newer": false })),
        Some(movepkg::ImageVersion::Newer) => Ok(json!({ "version": found, "newer": true })),
        Some(movepkg::ImageVersion::Older) => Err(format!("move-image-older: {found}")),
        Some(movepkg::ImageVersion::TooNew) => Err(format!("move-image-too-new: {found}")),
        None => Err(format!("move-image-unreadable: {found}")),
    }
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
    // Whether the project is this import's own is only known before its
    // first file is there.
    let database = c.profile.as_ref().map(|p| p.paths.database.clone()).unwrap_or_default();
    let own = record_of(&paths.webroot).project.as_deref() == Some(paths.project.as_str())
        || (!Path::new(&paths.project).join("compose.yaml").exists() && empty_or_missing(Path::new(&database)));
    record(&paths.webroot, |r| r.project = own.then(|| paths.project.clone()))?;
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
    let answer = super::web_station(
        ncm_core::protocol::WebStation::PhpProfile { profile: masked, managed: Vec::new(), keep: false },
        "move-import",
    )?;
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

/// The manager's blocks this installation needs. `here` says whether a
/// package already has one (another installation uses it): that one stays.
fn wanted_block(name: &str, p: Option<&ncm_api::Profile>, here: impl Fn(BlockFile) -> bool) -> Option<BlockFile> {
    match name {
        "apache_user_conf"
            if p.is_none_or(|p| p.runtime.web_server == ncm_api::WebServer::Apache && p.runtime.kind == ncm_api::RuntimeKind::Native) =>
        {
            Some(BlockFile::ApacheUserConf)
        }
        "sysctl" => Some(BlockFile::Sysctl),
        "redis_package_conf" if p.is_some_and(|p| p.cache.kind == ncm_api::CacheKind::RedisPackage) => {
            Some(BlockFile::RedisPackageConf).filter(|f| !here(*f))
        }
        // MariaDB reads it at its next start, which is left to the user:
        // other packages may use this server.
        "mariadb10_cnf" if p.is_some_and(|p| p.database.kind == ncm_api::DatabaseKind::Mariadb10Package) => {
            Some(BlockFile::Mariadb10Cnf).filter(|f| !here(*f))
        }
        _ => None,
    }
}

fn import_blocks(c: &Contents) -> Result<Value, String> {
    let mut written = 0;
    for (name, body) in &c.blocks {
        let Some(file) = wanted_block(name, c.profile.as_ref(), |f| !files::read_block(f).trim().is_empty()) else { continue };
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
/// `owner` when given).
fn folder_beneath(root: BorrowedFd<'_>, rel: &str, owner: Option<(u32, u32)>) -> io::Result<OwnedFd> {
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
        if made && owner.is_some() {
            safe_fs::set_owner_mode(current.as_fd(), owner, 0o750)?;
        }
    }
    Ok(current)
}

/// Unpacks a program archive below the open, empty folder `root` by the
/// import rules: regular files, folders and relative links that stay
/// inside; anything else stops the import.
pub fn extract_program<R: Read>(root: BorrowedFd<'_>, reader: R, owner: Option<(u32, u32)>) -> Result<(pkg::ArchiveCount, R), String> {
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
                let d = folder_beneath(root, path.trim_end_matches('/'), owner).map_err(|e| format!("{path}: {e}"))?;
                if owner.is_some() {
                    // The archive's mode, as the old NAS had it.
                    safe_fs::set_owner_mode(d.as_fd(), owner, (mode & 0o775) | 0o700).map_err(|e| format!("{path}: {e}"))?;
                }
            }
            tar::EntryType::Regular if movepkg::program_entry(&path, false) => {
                let dir = folder_beneath(root, parent, owner).map_err(|e| format!("{path}: {e}"))?;
                let mut file = safe_fs::create_new_at(dir.as_fd(), OsStr::new(name), mode | 0o400).map_err(|e| format!("{path}: {e}"))?;
                if owner.is_some() {
                    safe_fs::set_owner_mode(file.as_fd(), owner, mode | 0o400).map_err(|e| format!("{path}: {e}"))?;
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
                let dir = folder_beneath(root, parent, owner).map_err(|e| format!("{path}: {e}"))?;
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
fn import_program(dir: BorrowedFd<'_>, m: &movepkg::Manifest, passphrase: &str, paths: &Paths, docker: bool) -> Result<Value, String> {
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
    let owner = owners(docker)?.program;
    safe_fs::set_owner_mode(root.as_fd(), Some(owner), 0o750).map_err(|e| e.to_string())?;
    let id = rustix::fs::fstat(&root).map(|st| safe_fs::file_id(&st)).map_err(|e| e.to_string())?;
    record(&paths.webroot, |r| {
        r.webroot_id = Some(id);
        r.trial = Some(m.kind == movepkg::PackageKind::Trial);
        r.data.clone_from(&paths.data);
        r.discarding = false;
    })?;
    let part = m.files.iter().find(|f| f.name == movepkg::PROGRAM).cloned().ok_or("move-parts")?;
    let (reader, tally) = pkg::open_part(dir, &part, passphrase)?;
    let (count, rest) = extract_program(root.as_fd(), reader, Some(owner))?;
    pkg::finish_part(rest, &tally, &part)?;
    Ok(json!({ "files": count.files, "bytes": count.bytes, "links": count.links }))
}

/// `config/*.php` into the webroot, owned by `http` like Nextcloud's own.
fn import_config(c: &Contents, paths: &Paths, docker: bool, trial: bool) -> Result<Value, String> {
    let root = safe_fs::open_dir_nofollow(Path::new(&paths.webroot)).map_err(|e| e.to_string())?;
    if !root_has(&root, "occ") {
        return Err("move-program-missing".into());
    }
    let config = folder_beneath(root.as_fd(), "config", None).map_err(|e| e.to_string())?;
    let owner = owners(docker)?.config;
    safe_fs::set_owner_mode(config.as_fd(), Some(owner), 0o750).map_err(|e| e.to_string())?;
    for (name, text) in &c.config_files {
        if !movepkg::config_file_name(name) {
            return Err(format!("content-refused: {name}"));
        }
        // A trial is in maintenance mode from its first moment on.
        let text = if trial && name == "config.php" { movepkg::with_maintenance(text) } else { text.clone() };
        safe_fs::write_atomic_at(config.as_fd(), OsStr::new(name), text.as_bytes(), 0o640, Some(owner)).map_err(|e| e.to_string())?;
    }
    Ok(json!({ "files": c.config_files.len() }))
}

fn root_has(root: &OwnedFd, name: &str) -> bool {
    rustix::fs::statat(root, name, AtFlags::SYMLINK_NOFOLLOW)
        .is_ok_and(|st| rustix::fs::FileType::from_raw_mode(st.st_mode) == rustix::fs::FileType::RegularFile)
}

/// Where the installation's database runs, with its connection from
/// `config.php`.
struct Database {
    /// The container behind the socket; `None`: the MariaDB 10 package.
    container: Option<String>,
    socket: String,
    name: String,
    user: String,
    password: String,
}

const MARIADB10: &str = "/usr/local/mariadb10/bin/mysql";

impl Database {
    /// The client as `user`, with standard input piped; the password goes
    /// through the environment.
    fn client(&self, user: &str, password: &str, args: &[&str]) -> Command {
        let mut cmd = match &self.container {
            Some(c) => {
                let mut cmd = Command::new(DOCKER);
                cmd.args(["exec", "-i", "-e", "MYSQL_PWD", c, "mariadb"]);
                cmd
            }
            None => {
                let mut cmd = Command::new(MARIADB10);
                cmd.arg(format!("--socket={}", self.socket));
                cmd
            }
        };
        cmd.args(["--default-character-set=utf8mb4", "-u", user]).args(args).env("MYSQL_PWD", password);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd
    }

    /// An error text without any password.
    fn excerpt(&self, stderr: &[u8], max: usize) -> String {
        let mut text = files::mask(&String::from_utf8_lossy(stderr));
        if !self.password.is_empty() {
            text = text.replace(&self.password, "***");
        }
        ncm_core::secrets::mask_and_shorten(&text, max)
    }

    /// Runs short SQL from standard input; answers its rows or the error.
    fn sql(&self, user: &str, password: &str, args: &[&str], sql: &str) -> Result<String, String> {
        let mut child = self.client(user, password, args).spawn().map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            // A refused login closes the pipe first; its message counts.
            let _ = std::io::Write::write_all(&mut stdin, sql.as_bytes());
        }
        let o = child.wait_with_output().map_err(|e| e.to_string())?;
        if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).into_owned()) } else { Err(self.excerpt(&o.stderr, 300)) }
    }

    /// Tables in the database, as the installation's own account sees it.
    fn tables(&self) -> Result<u64, String> {
        let sql = "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE();\n";
        self.sql(&self.user, &self.password, &["-N", &self.name], sql)?.trim().parse().map_err(|_| "answer".to_string())
    }

    /// Empties the database. Its own account may do that to its own
    /// database; the manager knows no root password for a container of the
    /// user's own, so that is only the second try.
    fn empty(&self) -> Result<(), String> {
        let sql = movepkg::empty_database_sql(&self.name);
        let first = match self.sql(&self.user, &self.password, &[], &sql) {
            Ok(_) => return Ok(()),
            Err(e) => e,
        };
        if self.container.is_some()
            && let Some(root) = files::secret(ncm_core::config::secret::DB_ROOT)
        {
            return self.sql("root", &root, &[], &sql).map(|_| ()).map_err(|e| format!("move-database-empty: {e}"));
        }
        Err(format!("move-database-empty: {first}"))
    }

    /// Name of the place in the record of an import.
    fn place(&self) -> String {
        self.container.clone().unwrap_or_else(|| "package:MariaDB10".into())
    }
}

/// What an error of MariaDB's client means for the user.
fn create_error(text: &str) -> String {
    let code = |n: &str| text.contains(&format!("ERROR {n} "));
    if code("1045") {
        "move-database-root-password".into()
    } else if code("1819") {
        // Synology's package asks for upper and lower case, digits and
        // special characters.
        "move-database-password-policy".into()
    } else {
        format!("move-database-create: {text}")
    }
}

/// Makes the database and its account in the MariaDB 10 package with the
/// password the user gave. Nothing that exists is changed: neither an
/// account of that name nor a database with tables.
fn create_in_package(db: &Database, root_password: &str) -> Result<(), String> {
    if !movepkg::plain_database_names(&db.name, &db.user) {
        return Err("move-database-names".into());
    }
    let root = |sql: &str| db.sql("root", root_password, &["-N"], sql).map_err(|e| create_error(&e));
    let answer = root(&movepkg::database_taken_sql(&db.name, &db.user))?;
    let counts: Vec<u64> = answer.lines().filter_map(|l| l.trim().parse().ok()).collect();
    match counts.as_slice() {
        [0, 0] => {}
        [0, _] => return Err("move-database-not-empty".into()),
        [_, _] => return Err("move-database-user-exists".into()),
        _ => return Err("move-database-create: answer".into()),
    }
    root(&movepkg::create_database_sql(&db.name, &db.user, &db.password)).map(|_| ())
}

fn plain_name(name: &str) -> Result<(), String> {
    if name.is_empty() || !name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return Err("move-database-kind".into());
    }
    Ok(())
}

/// The database of a container installation: the connection is read from
/// the package, since the app that could run `config.php` is not up yet.
fn container_database(c: &Contents, project: &str) -> Result<Database, String> {
    let config = c.config_files.get("config.php").map_or("", String::as_str);
    let s = |k: &str| movepkg::php_config_string(config, k).unwrap_or_default();
    if s("dbtype") != "mysql" {
        return Err("move-database-kind".into());
    }
    plain_name(&s("dbname"))?;
    let container = super::ops::project_container(project, "mariadb").ok_or("move-database-unreachable")?;
    Ok(Database { container: Some(container), socket: String::new(), name: s("dbname"), user: s("dbuser"), password: s("dbpassword") })
}

/// The database `config.php` in the webroot names, and whether it is the
/// MariaDB 10 package.
fn native_database(php: &str, webroot: &str) -> Result<(Database, bool), String> {
    let instance = InstanceRef { kind: ncm_api::InstanceKind::Native, path: webroot.into(), container: String::new(), php: php.into() };
    let code = "$CONFIG=[];include 'config/config.php';echo \"\\n@@NCM@@\".json_encode(['t'=>$CONFIG['dbtype']??'','h'=>$CONFIG['dbhost']??'','n'=>$CONFIG['dbname']??'','u'=>$CONFIG['dbuser']??'','p'=>$CONFIG['dbpassword']??'']);";
    let out = observe::php_code(&instance, code, 30);
    let c: Value = out.stdout.split_once("@@NCM@@").and_then(|(_, j)| serde_json::from_str(j.trim()).ok()).ok_or("db-config")?;
    let s = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    if s("t") != "mysql" {
        return Err("move-database-kind".into());
    }
    plain_name(&s("n"))?;
    let socket = s("h").split_once(':').map(|x| x.1.to_string()).filter(|s| s.starts_with('/')).ok_or("move-database-socket")?;
    let container = super::ops::container_for_socket(&socket);
    let in_package = container.is_none() && movepkg::MARIADB10_SOCKETS.contains(&socket.as_str()) && Path::new(MARIADB10).exists();
    if container.is_none() && !in_package {
        return Err("move-database-unreachable".into());
    }
    Ok((Database { container, socket, name: s("n"), user: s("u"), password: s("p") }, in_package))
}

/// The dump into the empty database of the manager's container or of the
/// MariaDB 10 package, read straight from the encrypted part.
fn import_database(
    dir: BorrowedFd<'_>,
    m: &movepkg::Manifest,
    passphrase: &str,
    paths: &Paths,
    old_data: &str,
    root_password: &str,
    docker: Option<&Contents>,
) -> Result<Value, String> {
    let (db, in_package) = match docker {
        Some(c) => (container_database(c, &paths.project)?, false),
        None => native_database(&m.php_version, &paths.webroot)?,
    };
    let mut tables = db.tables();
    if in_package {
        if tables.is_err() {
            if root_password.is_empty() {
                return Err("move-database-login".into());
            }
            create_in_package(&db, root_password)?;
            tables = db.tables();
        }
    } else {
        // The container may still be starting.
        for _ in 0..60 {
            if tables.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
            tables = db.tables();
        }
    }
    let here = Some((db.place(), db.name.clone()));
    match tables {
        Err(_) => return Err("move-database-unreachable".into()),
        Ok(0) => {}
        Ok(_) => {
            // Only a database an earlier import filled is emptied again.
            if record_of(&paths.webroot).database != here {
                return Err("move-database-not-empty".into());
            }
            db.empty()?;
        }
    }
    record(&paths.webroot, |r| r.database = here)?;
    let part = m.files.iter().find(|f| f.name == movepkg::DATABASE).cloned().ok_or("move-parts")?;
    let (mut reader, tally) = pkg::open_part(dir, &part, passphrase)?;
    let mut child = db.client(&db.user, &db.password, &[&db.name]).stdout(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().ok_or("db-stdin")?;
    let copied = io::copy(&mut reader, &mut stdin);
    drop(stdin);
    let result = child.wait_with_output().map_err(|e| e.to_string())?;
    // A failed client closes the pipe: its own message says why.
    if !result.status.success() {
        return Err(format!("move-database-import: {}", db.excerpt(&result.stderr, 500)));
    }
    let n = copied.map_err(|e| format!("move-part-damaged: {e}"))?;
    pkg::finish_part(reader, &tally, &part)?;
    // Another data folder here: Nextcloud names its storage after the folder.
    let mut storage = false;
    if !old_data.is_empty() && old_data.trim_end_matches('/') != paths.data.trim_end_matches('/') {
        let config = std::fs::read_to_string(format!("{}/config/config.php", paths.webroot)).unwrap_or_default();
        let prefix = movepkg::php_config_string(&config, "dbtableprefix").unwrap_or_else(|| "oc_".into());
        if !prefix.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
            return Err("move-database-prefix".into());
        }
        db.sql(&db.user, &db.password, &[&db.name], &movepkg::storage_rename_sql(&prefix, old_data, &paths.data))
            .map_err(|e| format!("move-database-storage: {e}"))?;
        storage = true;
    }
    Ok(json!({ "bytes": n, "storage_renamed": storage }))
}

fn empty_or_missing(dir: &Path) -> bool {
    match std::fs::read_dir(dir) {
        Ok(mut d) => d.next().is_none(),
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

/// Keeps which database folder belongs to the import's own project.
fn note_database_dir(c: &Contents, paths: &Paths) -> Result<(), String> {
    let Some(p) = &c.profile else { return Ok(()) };
    if record_of(&paths.webroot).project.is_none() || p.paths.database.is_empty() {
        return Ok(());
    }
    let Ok(dir) = safe_fs::open_dir_nofollow(Path::new(&p.paths.database)) else { return Ok(()) };
    let id = rustix::fs::fstat(&dir).map(|st| safe_fs::file_id(&st)).map_err(|e| e.to_string())?;
    record(&paths.webroot, |r| r.database_dir = Some((p.paths.database.clone(), id)))
}

/// Removes a folder of the import if it still is the one it made.
fn remove_own_dir(path: &str, id: Option<(u64, u64)>) -> Result<bool, String> {
    let (parent, name) = path.rsplit_once('/').ok_or("path-refused")?;
    let Ok(parent_real) = std::fs::canonicalize(parent) else { return Ok(false) };
    if !ncm_core::validate::valid_managed_path(&format!("{}/{name}", parent_real.display())) {
        return Err("path-refused".into());
    }
    remove_own_dir_in(&parent_real, name, id)
}

fn remove_own_dir_in(parent: &Path, name: &str, id: Option<(u64, u64)>) -> Result<bool, String> {
    let parent_fd = safe_fs::open_dir_nofollow(parent).map_err(|e| e.to_string())?;
    let stat = match rustix::fs::statat(&parent_fd, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(s) => s,
        Err(rustix::io::Errno::NOENT) => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };
    if rustix::fs::FileType::from_raw_mode(stat.st_mode) != rustix::fs::FileType::Directory || Some(safe_fs::file_id(&stat)) != id {
        return Err("move-folder-changed".into());
    }
    let cname = std::ffi::CString::new(name).map_err(|e| e.to_string())?;
    safe_fs::remove_tree_at(parent_fd.as_fd(), &cname, 0).map_err(|e| format!("{name}: {e}"))?;
    Ok(true)
}

/// Removes the manager's files of a project folder. Anything else in it
/// stays, and then so does the folder.
fn remove_project_files(project: &Path) -> Result<(), String> {
    let dir = match safe_fs::open_dir_nofollow(project) {
        Ok(d) => d,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    // The marker last: without it a stopped removal could not go on.
    for name in ["compose.yaml", ".env", "conf", "sockets", files::PROJECT_MARKER] {
        let cname = std::ffi::CString::new(name).map_err(|e| e.to_string())?;
        safe_fs::remove_tree_at(dir.as_fd(), &cname, 0).map_err(|e| format!("{name}: {e}"))?;
    }
    let _ = rustix::fs::unlinkat(&dir, "backups", AtFlags::REMOVEDIR);
    drop(dir);
    let _ = std::fs::remove_dir(project);
    Ok(())
}

/// Removes a trial import. Only the record decides what goes; the data
/// folder, secrets and settings other installations share stay.
pub fn discard(i: &InstanceRef) -> Result<Value, String> {
    let docker = i.kind != ncm_api::InstanceKind::Native;
    let (webroot, r) = records()
        .into_iter()
        .find(|(w, r)| if docker { r.project.as_deref() == Some(i.path.as_str()) } else { *w == i.path })
        .ok_or("move-not-trial")?;
    match r.trial {
        Some(true) => {}
        Some(false) => return Err("move-trial-live".into()),
        None => return Err("move-not-trial".into()),
    }
    // Where everything really is, links resolved.
    let real = |p: &str| std::fs::canonicalize(p).map_or_else(|_| p.to_string(), |r| r.to_string_lossy().into_owned());
    let project = r.project.clone().unwrap_or_default();
    let in_project = |name: &str| if project.is_empty() { String::new() } else { format!("{project}/{name}") };
    let mut trees = vec![webroot.clone(), in_project("conf"), in_project("sockets")];
    trees.extend(r.database_dir.iter().map(|(p, _)| p.clone()));
    let mut all: Vec<String> = trees.iter().filter(|t| !t.is_empty()).map(|t| real(t)).collect();
    all.extend(trees);
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    if !movepkg::data_is_apart(&r.data, &all) || !movepkg::data_is_apart(&real(&r.data), &all) {
        return Err("move-trial-data-inside".into());
    }
    let config = std::fs::read_to_string(format!("{webroot}/config/config.php")).unwrap_or_default();
    if !r.discarding && !config.is_empty() && !movepkg::php_config_true(&config, "maintenance") {
        return Err("move-trial-online".into());
    }
    record(&webroot, |x| x.discarding = true)?;

    let mut removed: Vec<&str> = Vec::new();
    // 1. The address, so nothing is served half removed.
    if !docker && let Some(service) = webstation::service_for_root(&webroot) {
        for (portal, _) in webstation::portals().iter().filter(|(_, s)| *s == service.id) {
            webstation::remove_portal(&portal.id)?;
        }
        webstation::remove_service(&service.id)?;
        if webstation::services().iter().any(|s| s.id == service.id) {
            return Err("service-still-there".into());
        }
        remove_nginx_rules(&service.id)?;
        removed.push("service");
    }
    // 2. Database and containers.
    if project.is_empty() {
        if r.database.is_some() && !config.is_empty() {
            let (db, _) = native_database(&i.php, &webroot)?;
            if r.database != Some((db.place(), db.name.clone())) {
                return Err("move-database-changed".into());
            }
            db.empty()?;
            removed.push("database content");
        }
    } else if Path::new(&project).join("compose.yaml").is_file() {
        let port = std::fs::read_to_string(Path::new(&project).join("compose.yaml")).ok().and_then(|t| movepkg::compose_app_port(&t));
        super::ops::compose(&project, ncm_core::protocol::ComposeAction::Down)?;
        if let Some(port) = port {
            webstation::remove_reverse_proxy_to(port)?;
        }
        removed.push("containers");
    }
    // 3. The PHP profile, unless another website took it up.
    if let Some(name) = &r.php_profile
        && let Some(uuid) = webstation::php_profile_by_name(name).and_then(|p| p.get("uuid").and_then(Value::as_str).map(str::to_string))
        && !webstation::services().iter().any(|s| s.php_profile_uuid.as_deref() == Some(uuid.as_str()))
    {
        webstation::delete_php_profile(&uuid)?;
        removed.push("PHP profile");
    }
    // 4. Program, database folder and project files.
    if remove_own_dir(&webroot, r.webroot_id)? {
        removed.push("program");
    }
    if let Some((path, id)) = &r.database_dir
        && remove_own_dir(path, Some(*id))?
    {
        removed.push("database folder");
    }
    if !project.is_empty() {
        remove_project_files(Path::new(&project))?;
        removed.push("project");
    }
    forget(&webroot)?;
    Ok(json!({ "removed": removed, "log": format!("removed: {}; kept: {}", removed.join(", "), r.data) }))
}

/// The manager's nginx rules of a service that is gone.
fn remove_nginx_rules(service: &str) -> Result<(), String> {
    let Some(path) = ncm_core::config::nginx::user_conf_path(service) else { return Ok(()) };
    if !Path::new(&path).is_file() {
        return Ok(());
    }
    std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    if let Some(dir) = Path::new(&path).parent() {
        let _ = std::fs::remove_dir(dir);
    }
    if super::exec::Run::new("/usr/bin/nginx", ["-t"]).timeout(30).run().ok() {
        let _ = super::exec::Run::new("/usr/syno/bin/synosystemctl", ["reload", "nginx"]).timeout(60).run();
    }
    Ok(())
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
    fn only_the_imports_own_folder_is_removed() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let id = |p: &Path| std::fs::metadata(p).map(|m| (m.dev(), m.ino())).ok();
        let own = dir.path().join("nc");
        std::fs::create_dir_all(own.join("apps")).unwrap();
        std::fs::write(own.join("apps/a"), "x").unwrap();
        // Links in it are removed, never followed.
        let data = dir.path().join("data");
        std::fs::create_dir(&data).unwrap();
        std::fs::write(data.join("file"), "keep").unwrap();
        std::os::unix::fs::symlink(&data, own.join("data")).unwrap();
        // Another folder of that name, or an unknown one, stays.
        assert_eq!(remove_own_dir_in(dir.path(), "nc", id(&data)).unwrap_err(), "move-folder-changed");
        assert_eq!(remove_own_dir_in(dir.path(), "nc", None).unwrap_err(), "move-folder-changed");
        assert!(own.join("apps/a").is_file());
        assert_eq!(remove_own_dir_in(dir.path(), "nc", id(&own)), Ok(true));
        assert!(!own.exists());
        assert_eq!(std::fs::read_to_string(data.join("file")).unwrap(), "keep");
        // Going on after a stop: what is gone is fine.
        assert_eq!(remove_own_dir_in(dir.path(), "nc", None), Ok(false));
        // A link in its place is not followed either.
        std::os::unix::fs::symlink(&data, dir.path().join("nc")).unwrap();
        assert!(remove_own_dir_in(dir.path(), "nc", id(&data)).is_err());
        assert!(data.join("file").is_file());
    }

    #[test]
    fn a_project_folder_keeps_what_is_not_the_managers() {
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str| {
            let p = dir.path().join(name);
            std::fs::create_dir_all(p.join("conf")).unwrap();
            std::fs::create_dir_all(p.join("sockets/mysqld")).unwrap();
            std::fs::create_dir_all(p.join("backups")).unwrap();
            for f in ["compose.yaml", ".env", "conf/redis.conf", files::PROJECT_MARKER] {
                std::fs::write(p.join(f), "x").unwrap();
            }
            p
        };
        let clean = make("clean");
        remove_project_files(&clean).unwrap();
        assert!(!clean.exists());
        remove_project_files(&clean).unwrap();
        let used = make("used");
        std::fs::write(used.join("backups/dump.sql"), "keep").unwrap();
        std::fs::create_dir(used.join("mydata")).unwrap();
        remove_project_files(&used).unwrap();
        let mut left: Vec<String> =
            std::fs::read_dir(&used).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["backups", "mydata"]);
        assert!(empty_or_missing(&used.join("mydata")) && empty_or_missing(&used.join("none")) && !empty_or_missing(&used));
    }

    #[test]
    fn an_installation_in_use_is_never_replaced() {
        let made = ImportRecord { webroot_id: Some((1, 2)), ..Default::default() };
        let (on, off) = ("'maintenance' => true,", "'maintenance' => false,");
        let of = |trial: Option<bool>| ImportRecord { trial, ..made.clone() };
        assert!(in_use(&of(Some(false)), off));
        // Imports of older versions do not say what they were.
        assert!(in_use(&of(None), off));
        // A final state that stopped halfway, a trial, and nothing yet.
        assert!(!in_use(&of(Some(false)), on));
        assert!(!in_use(&of(Some(true)), off));
        assert!(!in_use(&of(Some(false)), ""));
        assert!(!in_use(&ImportRecord::default(), off));
    }

    #[test]
    fn only_trials_that_made_something_are_listed() {
        let mut r = ImportRecord { trial: Some(true), php: "8.4".into(), ..Default::default() };
        assert_eq!(unfinished_entry("/volume1/web/nc", &r), None);
        r.php_profile = Some("NC".into());
        assert_eq!(unfinished_entry("/volume1/web/nc", &r), Some(json!({ "path": "/volume1/web/nc", "kind": "native", "php": "8.4" })));
        r.docker = true;
        assert_eq!(unfinished_entry("/volume1/docker/nc/html", &r), None);
        r.project = Some("/volume1/docker/nc".into());
        assert_eq!(unfinished_entry("/volume1/docker/nc/html", &r).unwrap()["path"], "/volume1/docker/nc");
        r.trial = Some(false);
        assert_eq!(unfinished_entry("/volume1/docker/nc/html", &r), None);
    }

    #[test]
    fn leftovers_name_what_is_not_here() {
        let rows = "E\t/Photos\t/volume1/photo\nE\t/Music\t/volume2/music\nA\tpreviewgenerator\tpath\t1\nP\tfiles\tlast\t12\nbroken\n";
        let v = parse_leftovers(rows, |p| p == "/volume2/music");
        assert_eq!(v["external"], json!([{ "mount": "/Photos", "path": "/volume1/photo" }]));
        assert_eq!(v["settings"][0], json!({ "app": "previewgenerator", "key": "path", "accounts": false, "count": 1 }));
        assert_eq!(v["settings"][1]["count"], 12);
        assert_eq!(v["settings"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn records_of_older_versions_are_read() {
        let r: ImportRecord = serde_json::from_str(r#"{"webroot_id":[1,2],"php_profile":"NC","database":["c","d"]}"#).unwrap();
        assert_eq!((r.trial, r.project, r.discarding), (None, None, false));
    }

    #[test]
    fn database_errors_are_told_apart() {
        assert_eq!(create_error("ERROR 1045 (28000): Access denied for user 'root'@'localhost'"), "move-database-root-password");
        assert_eq!(create_error("ERROR 1819 (HY000) at line 3: Your password does not satisfy"), "move-database-password-policy");
        assert!(create_error("ERROR 1044 (42000): x").starts_with("move-database-create: "));
    }

    #[test]
    fn only_the_blocks_the_installation_needs() {
        let none = |_: BlockFile| false;
        let mut p = ncm_api::Profile::default();
        assert_eq!(wanted_block("apache_user_conf", Some(&p), none), Some(BlockFile::ApacheUserConf));
        assert_eq!(wanted_block("redis_package_conf", Some(&p), none), None);
        assert_eq!(wanted_block("mariadb10_cnf", Some(&p), none), None);
        p.runtime.web_server = ncm_api::WebServer::Nginx;
        p.cache.kind = ncm_api::CacheKind::RedisPackage;
        assert_eq!(wanted_block("apache_user_conf", Some(&p), none), None);
        assert_eq!(wanted_block("sysctl", Some(&p), none), Some(BlockFile::Sysctl));
        assert_eq!(wanted_block("redis_package_conf", Some(&p), none), Some(BlockFile::RedisPackageConf));
        assert_eq!(wanted_block("redis_package_conf", Some(&p), |_| true), None);
        p.database.kind = ncm_api::DatabaseKind::Mariadb10Package;
        assert_eq!(wanted_block("mariadb10_cnf", Some(&p), none), Some(BlockFile::Mariadb10Cnf));
        assert_eq!(wanted_block("mariadb10_cnf", Some(&p), |_| true), None);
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
