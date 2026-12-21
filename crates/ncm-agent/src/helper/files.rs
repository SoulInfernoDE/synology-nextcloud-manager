//! Files the helper owns: secrets, managed files and blocks, backups.
//!
//! Every target path is built here from a validated name and checked again
//! after symbolic links are resolved. Writes are atomic and keep owner and
//! mode; the previous content goes into the backup of the plan first.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use base64::Engine;
use ncm_core::config::{self, blocks};
use ncm_core::protocol::{BlockFile, ManagedFile};
use serde::{Deserialize, Serialize};

use crate::state::write_atomic;

/// Root-only folder of the helper on the system partition (small files only).
pub fn home() -> PathBuf {
    std::env::var_os("NCM_HELPER_HOME").map_or_else(|| PathBuf::from("/usr/local/etc/ncmanager"), PathBuf::from)
}

fn ensure_home() -> std::io::Result<PathBuf> {
    let h = home();
    std::fs::create_dir_all(h.join("backups"))?;
    std::fs::set_permissions(&h, std::fs::Permissions::from_mode(0o700))?;
    Ok(h)
}

// ---------------------------------------------------------------- secrets

fn secrets_path() -> PathBuf {
    home().join("secrets.json")
}

/// What move imports made on this NAS (only the helper writes it).
pub fn move_imports_path() -> PathBuf {
    home().join("move-imports.json")
}

fn load_secrets() -> BTreeMap<String, String> {
    std::fs::read(secrets_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_secrets(s: &BTreeMap<String, String>) -> std::io::Result<()> {
    ensure_home()?;
    write_atomic(&secrets_path(), &serde_json::to_vec(s).unwrap_or_default(), 0o600)
}

/// Creates a random secret if it does not exist yet. Returns whether it is new.
pub fn ensure_secret(name: &str) -> std::io::Result<bool> {
    let mut s = load_secrets();
    if s.contains_key(name) {
        return Ok(false);
    }
    // Letters and digits only: the value goes into URLs, ini and YAML files.
    let value: String = crate::auth::random_token(24).chars().filter(char::is_ascii_alphanumeric).collect();
    s.insert(name.into(), value);
    save_secrets(&s)?;
    Ok(true)
}

pub fn set_secret(name: &str, value: &str) -> std::io::Result<()> {
    let mut s = load_secrets();
    s.insert(name.into(), value.into());
    save_secrets(&s)
}

pub fn secret(name: &str) -> Option<String> {
    load_secrets().get(name).cloned()
}

/// Fills the placeholders of a text.
pub fn fill(text: &str) -> Result<String, String> {
    let s = load_secrets();
    config::fill_secrets(text, |n| s.get(n).cloned())
}

/// Puts the placeholders back for every known secret in a text.
pub fn mask(text: &str) -> String {
    let mut out = text.to_string();
    for (name, value) in load_secrets() {
        if value.len() >= 6 {
            out = out.replace(&value, &config::secret(&name));
        }
    }
    out
}

// ---------------------------------------------------------- managed paths

/// Marker file in project folders the manager created.
pub const PROJECT_MARKER: &str = ".ncmanager-project";

/// Resolves a path whose last parts may not exist yet: the existing part is
/// canonicalized, the rest appended.
pub fn resolve(path: &Path) -> std::io::Result<PathBuf> {
    let mut existing = path.to_path_buf();
    let mut rest = Vec::new();
    while !existing.exists() {
        let name = existing.file_name().map(std::ffi::OsStr::to_os_string);
        let Some(name) = name else { break };
        rest.push(name);
        if !existing.pop() {
            break;
        }
    }
    let mut real = std::fs::canonicalize(&existing)?;
    for part in rest.into_iter().rev() {
        real.push(part);
    }
    Ok(real)
}

fn allowed_roots_ok(real: &Path, roots: &[&str]) -> bool {
    let s = real.to_string_lossy();
    roots.iter().any(|r| ncm_core::validate::is_inside(&s, r)) || {
        // Packages live on volumes (`/volumeN/@appstore`, `@appconf`).
        let re = regex::Regex::new(r"^/volume[0-9]+/@app(store|conf|data)/").expect("static regex");
        re.is_match(&s)
    }
}

/// Where a managed file lives, with owner mode.
pub struct Target {
    pub path: PathBuf,
    pub mode: u32,
    /// Project folder that must carry the marker.
    pub project: Option<PathBuf>,
}

pub fn target(file: &ManagedFile) -> Result<Target, String> {
    let (path, mode, project) = match file {
        ManagedFile::PhpCliIni { php } => {
            let dir = config::php::cli_ini_dir(php);
            if !Path::new(&dir).is_dir() {
                return Err(format!("php-cli-dir-missing: {dir}"));
            }
            (format!("{dir}/{}", config::php::CLI_INI_NAME), 0o644, None)
        }
        ManagedFile::NginxUserConf { service } => {
            let p = config::nginx::user_conf_path(service).ok_or("service-id")?;
            (p, 0o644, None)
        }
        ManagedFile::Compose { project } => (format!("{project}/compose.yaml"), 0o644, Some(project.clone())),
        ManagedFile::ComposeEnv { project } => (format!("{project}/.env"), 0o600, Some(project.clone())),
        ManagedFile::MariadbCnf { project } => (format!("{project}/conf/mariadb.cnf"), 0o644, Some(project.clone())),
        ManagedFile::RedisConf { project } => (format!("{project}/conf/redis.conf"), 0o644, Some(project.clone())),
    };
    let real = resolve(Path::new(&path)).map_err(|e| format!("resolve: {e}"))?;
    let roots: &[&str] = match file {
        ManagedFile::PhpCliIni { .. } => &["/usr/local/etc"],
        ManagedFile::NginxUserConf { .. } => &["/usr/local/etc/nginx/conf.d"],
        _ => &[],
    };
    if project.is_none() && !allowed_roots_ok(&real, roots) {
        return Err(format!("path-refused: {}", real.display()));
    }
    let project = match project {
        Some(p) => {
            let real_project = resolve(Path::new(&p)).map_err(|e| format!("resolve: {e}"))?;
            let s = real_project.to_string_lossy().to_string();
            if !ncm_core::protocol::valid_project(&s) || !real.starts_with(&real_project) {
                return Err(format!("path-refused: {}", real.display()));
            }
            Some(real_project)
        }
        None => None,
    };
    Ok(Target { path: real, mode, project })
}

/// A project folder may be written if it is new, empty or ours.
pub fn project_writable(project: &Path) -> bool {
    if !project.exists() {
        return true;
    }
    if project.join(PROJECT_MARKER).exists() {
        return true;
    }
    // A folder with nothing but empty folders (left by an earlier attempt)
    // belongs to nobody yet; a foreign project always has files.
    only_empty_dirs(project, 0)
}

fn only_empty_dirs(dir: &Path, depth: usize) -> bool {
    if depth > 4 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries
        .filter_map(Result::ok)
        .all(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()) && only_empty_dirs(&e.path(), depth + 1))
}

pub fn block_target(file: BlockFile) -> (&'static str, &'static str) {
    match file {
        BlockFile::ApacheUserConf => (config::apache::USER_CONF, "#"),
        BlockFile::Sysctl => (config::sysctl::FILE, "#"),
        BlockFile::Mariadb10Cnf => ("/var/packages/MariaDB10/etc/my.cnf", "#"),
        BlockFile::RedisPackageConf => (config::redis::PACKAGE_CONF, "#"),
    }
}

// ---------------------------------------------------------------- backups

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub created_at: u64,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    /// A file and its content before (base64), or none if it did not exist.
    File { path: String, before: Option<String>, mode: u32, uid: u32, gid: u32 },
    /// The PHP package's list of extensions, which got one entry. Undo
    /// takes out that entry only: an update may have brought a newer list.
    ExtensionList { path: String },
    /// A Web Station PHP profile before (masked by nothing: root only).
    PhpProfile { profile: serde_json::Value },
    /// Settings of a service the user runs; undone by `own::undo`.
    OwnService(Box<super::own::Undo>),
}

fn valid_backup_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn manifest_path(id: &str) -> PathBuf {
    home().join("backups").join(format!("{id}.json"))
}

pub fn load_manifest(id: &str) -> Option<Manifest> {
    if !valid_backup_id(id) {
        return None;
    }
    std::fs::read(manifest_path(id)).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

fn add_item(id: &str, item: Item) -> Result<(), String> {
    if !valid_backup_id(id) {
        return Err("backup-id".into());
    }
    ensure_home().map_err(|e| e.to_string())?;
    let mut m = load_manifest(id).unwrap_or_else(|| Manifest { id: id.into(), created_at: ncm_core::now(), items: Vec::new() });
    // The first state before a plan counts; later writes of the same file keep it.
    let duplicate = match &item {
        Item::File { path, .. } => m.items.iter().any(|i| matches!(i, Item::File { path: p, .. } if p == path)),
        Item::ExtensionList { path } => m.items.iter().any(|i| matches!(i, Item::ExtensionList { path: p } if p == path)),
        Item::OwnService(u) => m.items.iter().any(|i| matches!(i, Item::OwnService(x) if x.path == u.path)),
        Item::PhpProfile { profile } => {
            m.items.iter().any(|i| matches!(i, Item::PhpProfile { profile: p } if p.get("uuid") == profile.get("uuid")))
        }
    };
    if !duplicate {
        m.items.push(item);
    }
    write_atomic(&manifest_path(id), &serde_json::to_vec_pretty(&m).unwrap_or_default(), 0o600).map_err(|e| e.to_string())?;
    prune_backups();
    Ok(())
}

/// Keeps the 50 newest backups.
fn prune_backups() {
    let dir = home().join("backups");
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> =
        entries.filter_map(Result::ok).filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    files.sort();
    while files.len() > 50 {
        let (_, path) = files.remove(0);
        let _ = std::fs::remove_file(path);
    }
}

pub fn backup_file(id: &str, path: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let (before, mode, uid, gid) = match std::fs::metadata(path) {
        Ok(meta) => {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            (Some(base64::engine::general_purpose::STANDARD.encode(bytes)), meta.mode() & 0o7777, meta.uid(), meta.gid())
        }
        Err(_) => (None, 0o644, 0, 0),
    };
    add_item(id, Item::File { path: path.to_string_lossy().into_owned(), before, mode, uid, gid })
}

pub fn backup_own(id: &str, undo: super::own::Undo) -> Result<(), String> {
    add_item(id, Item::OwnService(Box::new(undo)))
}

pub fn backup_profile(id: &str, profile: serde_json::Value) -> Result<(), String> {
    add_item(id, Item::PhpProfile { profile })
}

/// Writes a file atomically with owner and mode. Owner and mode are set on
/// the exclusive temporary file before the rename, never by path; a link in
/// place of the target is refused.
pub fn write_file(path: &Path, content: &[u8], mode: u32, uid: u32, gid: u32) -> Result<(), String> {
    crate::safe_fs::write_atomic(path, content, mode, Some((uid, gid))).map_err(|e| format!("write {}: {e}", path.display()))
}

/// Writes a file that is there already, with the owner and mode it has.
fn write_keeping_owner(path: &Path, content: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    write_file(path, content, m.mode() & 0o7777, m.uid(), m.gid())
}

/// The folder of an installed PHP package, resolved.
pub fn php_package(php_version: &str) -> Option<PathBuf> {
    let name = config::extension_list::package(php_version);
    let real = std::fs::canonicalize(format!("/var/packages/{name}/target")).ok()?;
    let expected = regex::Regex::new(r"^/volume[0-9]+/@appstore/PHP[0-9]+\.[0-9]+$").expect("static regex");
    (expected.is_match(&real.to_string_lossy()) && real.file_name()? == name.as_str()).then_some(real)
}

/// Adds `redis` to the extensions Web Station offers. Answers whether the
/// list changed.
pub fn list_redis_extension(php_version: &str, backup: &str) -> Result<bool, String> {
    let dir = php_package(php_version).ok_or("php-missing")?;
    // Without the module the entry would offer something that cannot work.
    if !dir.join(config::extension_list::module(php_version)).is_file() {
        return Err("php-redis-missing".into());
    }
    let path = dir.join(config::extension_list::FILE);
    let text = read_nofollow(&path);
    let new = config::extension_list::with_redis(&text).ok_or("extension-list-unknown")?;
    if new == text {
        return Ok(false);
    }
    add_item(backup, Item::ExtensionList { path: path.to_string_lossy().into_owned() })?;
    write_keeping_owner(&path, new.as_bytes())?;
    Ok(true)
}

/// Restores the files of a manifest; profiles are returned for the caller.
pub fn restore_files(m: &Manifest) -> Result<Vec<serde_json::Value>, String> {
    let mut profiles = Vec::new();
    for item in m.items.iter().rev() {
        match item {
            Item::File { path, before: Some(b64), mode, uid, gid } => {
                let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
                write_file(Path::new(path), &bytes, *mode, *uid, *gid)?;
            }
            Item::File { path, before: None, .. } => {
                let _ = std::fs::remove_file(path);
            }
            Item::ExtensionList { path } => {
                let path = Path::new(path);
                let text = read_nofollow(path);
                let before = ncm_core::config::extension_list::without_entry(&text);
                if before != text {
                    write_keeping_owner(path, before.as_bytes())?;
                }
            }
            Item::PhpProfile { profile } => profiles.push(profile.clone()),
            Item::OwnService(_) => {}
        }
    }
    Ok(profiles)
}

/// Replaces the manager's block in a shared file.
pub fn write_block(file: BlockFile, body: &str, backup: &str) -> Result<String, String> {
    let (path, comment) = block_target(file);
    // Only the folder is resolved: a link in place of the file itself is
    // never followed (the write below refuses it).
    let real = resolve_parent(Path::new(path))?;
    let allowed = ["/usr/local/etc/apache24", "/etc/sysctl.conf", "/var/packages/MariaDB10/etc", "/var/packages/redis/var"];
    let ok = match file {
        // The package's folder belongs to its own user: only exactly there.
        BlockFile::RedisPackageConf => {
            let dir = real.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
            dir == "/var/packages/redis/var" || regex::Regex::new(r"^/volume[0-9]+/@appdata/redis$").expect("static regex").is_match(&dir)
        }
        _ => allowed_roots_ok(&real, &allowed),
    };
    if !ok {
        return Err(format!("path-refused: {}", real.display()));
    }
    let before = read_nofollow(&real);
    let filled = fill(body)?;
    let after = blocks::replace(&before, comment, &filled);
    if after == before {
        return Ok(String::new());
    }
    backup_file(backup, &real)?;
    use std::os::unix::fs::MetadataExt;
    let (mode, uid, gid) = std::fs::metadata(&real).map_or((0o644, 0, 0), |m| (m.mode() & 0o7777, m.uid(), m.gid()));
    write_file(&real, after.as_bytes(), mode, uid, gid)?;
    Ok(real.to_string_lossy().into_owned())
}

pub fn read_block(file: BlockFile) -> String {
    mask(&read_block_raw(file))
}

/// The manager's block of a file with its secrets filled in (for the
/// encrypted move package only).
pub fn read_block_raw(file: BlockFile) -> String {
    let (path, comment) = block_target(file);
    let text = resolve_parent(Path::new(path)).map(|p| read_nofollow(&p)).unwrap_or_default();
    blocks::extract(&text, comment).unwrap_or_default()
}

/// The real folder of `path` with the file name appended (not resolved).
fn resolve_parent(path: &Path) -> Result<PathBuf, String> {
    let name = path.file_name().ok_or("path-refused")?;
    let dir = path.parent().ok_or("path-refused")?;
    Ok(resolve(dir).map_err(|e| e.to_string())?.join(name))
}

/// Reads a text file without following a link in its place; empty if it is
/// missing, a link or not a regular file.
pub fn read_nofollow(path: &Path) -> String {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let Ok(mut f) = std::fs::OpenOptions::new().read(true).custom_flags(libc_nofollow()).open(path) else { return String::new() };
    if !f.metadata().is_ok_and(|m| m.is_file()) {
        return String::new();
    }
    let mut text = String::new();
    let _ = f.by_ref().take(4 << 20).read_to_string(&mut text);
    text
}

fn libc_nofollow() -> i32 {
    rustix::fs::OFlags::NOFOLLOW.bits() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_keeps_missing_parts() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a/b/c.txt");
        let r = resolve(&p).unwrap();
        assert!(r.ends_with("a/b/c.txt"));
    }

    #[test]
    fn links_out_of_a_project_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("/etc", dir.path().join("conf")).unwrap();
        // A project below /tmp is no volume path in the first place.
        let t = target(&ManagedFile::MariadbCnf { project: dir.path().to_string_lossy().into_owned() });
        assert!(t.is_err());
    }

    #[test]
    fn projects_need_the_marker() {
        let dir = tempfile::tempdir().unwrap();
        assert!(project_writable(dir.path()));
        std::fs::write(dir.path().join("compose.yaml"), "x").unwrap();
        assert!(!project_writable(dir.path()));
        std::fs::write(dir.path().join(PROJECT_MARKER), "").unwrap();
        assert!(project_writable(dir.path()));
    }

    #[test]
    fn backup_ids() {
        assert!(valid_backup_id("plan-abc-1"));
        assert!(!valid_backup_id("../x"));
    }

    #[test]
    fn empty_folders_are_no_foreign_project() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("proj");
        std::fs::create_dir_all(p.join("sockets/redis")).unwrap();
        assert!(project_writable(&p));
        std::fs::write(p.join("compose.yaml"), "services: {}").unwrap();
        assert!(!project_writable(&p));
        std::fs::write(p.join(PROJECT_MARKER), "").unwrap();
        assert!(project_writable(&p));
    }
}
