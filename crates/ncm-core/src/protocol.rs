//! Protocol between the agent (package user) and the root helper.
//!
//! The helper accepts only the typed requests below; there is no request
//! that runs a command line or writes an arbitrary path. Every path is
//! derived by the helper itself from a validated reference (an installation,
//! a project folder, a Web Station service id) and checked again after
//! symbolic links are resolved.
//!
//! Transport: one JSON object per line over the helper's Unix socket, one
//! request per connection, answered by one [`Response`] line.

use serde::{Deserialize, Serialize};

use crate::config::compose::{MARIADB_UID, REDIS_UID, WWW_DATA_UID};
use crate::config::nextcloud::ALLOWED_COMMANDS;
use crate::validate::{is_inside, valid_managed_path, valid_volume_path};

/// Version of the protocol; the agent refuses a helper with another one.
pub const VERSION: u32 = 1;

/// Largest request line.
pub const MAX_REQUEST: usize = 4 << 20;

/// A Nextcloud the helper may act on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceRef {
    pub kind: ncm_api::InstanceKind,
    /// Webroot (native) or project folder (Docker).
    pub path: String,
    /// Container name of the app (Docker).
    #[serde(default)]
    pub container: String,
    /// PHP version for native installations, e.g. `8.4`.
    #[serde(default)]
    pub php: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// root:http 750/640, `apps`, `config`, `themes`, `updater` writable by http.
    Hardened,
    /// Everything http:http 750/640, as the updater needs.
    Updater,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComposeAction {
    Up,
    Down,
    Pull,
    Restart,
}

/// Files the helper writes completely.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ManagedFile {
    /// `/usr/local/etc/php<ver>/cli/conf.d/zz-nextcloud-manager.ini`
    PhpCliIni { php: String },
    /// `/usr/local/etc/nginx/conf.d/<service>/user.conf`
    NginxUserConf { service: String },
    /// `<project>/compose.yaml`
    Compose { project: String },
    /// `<project>/.env` (root only, 0600)
    ComposeEnv { project: String },
    /// `<project>/conf/mariadb.cnf`
    MariadbCnf { project: String },
    /// `<project>/conf/redis.conf`
    RedisConf { project: String },
}

/// Files the helper changes only inside the manager's block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockFile {
    /// `/usr/local/etc/apache24/sites-enabled/user.conf`
    ApacheUserConf,
    /// `/etc/sysctl.conf`
    Sysctl,
    /// `/var/packages/MariaDB10/etc/my.cnf`
    Mariadb10Cnf,
}

/// The DSM task for Nextcloud's background jobs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CronSpec {
    pub name: String,
    pub user: String,
    pub command: String,
    pub interval_minutes: u32,
    pub mail_on_error: bool,
}

/// Web Station objects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum WebStation {
    /// Add or update a PHP profile (parameters from `config::php::web_station_profile`).
    PhpProfile { profile: serde_json::Value },
    /// Create a web service for a webroot.
    CreateService { root: String, backend: u32, php_profile: String, display_name: String, timeout: u32 },
    /// Update the timeouts of a service.
    ServiceTimeouts { service: String, timeout: u32 },
    /// Create a name-based portal (HTTPS, HSTS) for a service.
    CreatePortal { service: String, fqdn: String, hsts: bool },
    /// Switch HSTS of a portal.
    PortalHsts { portal: String, hsts: bool },
    /// Reverse proxy entry of DSM's login portal (Docker variant).
    ReverseProxy { fqdn: String, port: u16, timeout: u32, hsts: bool },
}

/// A request to the helper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Version and sign of life.
    Ping,
    /// Memory, processors, PHP packages, interfaces, volumes.
    Facts,
    /// Find installations.
    Discover,
    /// Read the state of an installation.
    Observe {
        instance: InstanceRef,
        deep: bool,
    },
    /// Read a managed file; secrets are masked again before it is returned.
    ReadFile {
        file: ManagedFile,
    },
    ReadBlock {
        file: BlockFile,
    },
    /// Write a file; secrets are filled in, a backup is kept for `backup`.
    WriteFile {
        file: ManagedFile,
        content: String,
        backup: String,
    },
    WriteBlock {
        file: BlockFile,
        body: String,
        backup: String,
    },
    WebStation {
        call: WebStation,
        backup: String,
    },
    Occ {
        instance: InstanceRef,
        args: Vec<String>,
    },
    Permissions {
        instance: InstanceRef,
        mode: PermissionMode,
    },
    RemoveEaDir {
        instance: InstanceRef,
    },
    /// Create a folder (as shared folder right below a volume). Only new
    /// folders get owner and mode; an existing folder must already belong
    /// to `uid:gid`. Owners and modes are limited to [`FOLDER_OWNERS`] and
    /// [`FOLDER_MODES`].
    EnsureFolder {
        path: String,
        uid: u32,
        gid: u32,
        mode: u32,
    },
    Compose {
        project: String,
        action: ComposeAction,
    },
    SysctlApply,
    CronTask {
        spec: CronSpec,
    },
    /// Make sure a secret exists (random if new). Never returns the value.
    EnsureSecret {
        name: String,
    },
    /// Store a secret given by the user (e.g. the SMTP password).
    SetSecret {
        name: String,
        value: String,
    },
    /// Back up the database of an installation into its backup folder.
    DumpDatabase {
        instance: InstanceRef,
        target_dir: String,
    },
    /// Restore the files of a backup.
    Restore {
        backup: String,
    },
    /// Put `config/config.php` of a native installation into a backup
    /// (before `occ` changes it).
    BackupConfig {
        instance: InstanceRef,
        backup: String,
    },
    /// Request a URL of this NAS by host name and return the status code.
    Probe {
        fqdn: String,
        path: String,
    },
    /// Run Nextcloud's updater for the next version.
    Updater {
        instance: InstanceRef,
    },
    /// Download a Nextcloud release, check its SHA-256 and unpack it into
    /// an empty webroot (native installations).
    FetchNextcloud {
        webroot: String,
        major: Option<u32>,
    },
    /// Set the password of a Nextcloud account (given through the
    /// environment, never on a command line).
    SetUserPassword {
        instance: InstanceRef,
        user: String,
        password: String,
    },
    /// Upload the bundled PNG icon as favicon and app icon (Synology's
    /// ImageMagick draws no SVG, so Nextcloud cannot make its own).
    SetFavicon {
        instance: InstanceRef,
    },
    /// Errors from the logs, grouped and masked.
    Logs {
        instance: InstanceRef,
    },
    /// Anonymized diagnostic report; answers with its file name.
    Diagnostics,
    /// Remove the helper's DSM task (on uninstall).
    Retire,
}

/// The helper's answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    /// Error code, e.g. `path-refused`, `nginx-test-failed`.
    #[serde(default)]
    pub error: String,
    /// Output, shortened and masked.
    #[serde(default)]
    pub log: String,
    #[serde(default)]
    pub data: serde_json::Value,
}

impl Response {
    pub fn ok(data: serde_json::Value) -> Self {
        Self { ok: true, error: String::new(), log: String::new(), data }
    }

    pub fn fail(code: &str, log: impl Into<String>) -> Self {
        Self { ok: false, error: code.into(), log: log.into(), data: serde_json::Value::Null }
    }
}

/// Why a request was refused before anything happened.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("path refused: {0}")]
    Path(String),
    #[error("command refused: {0}")]
    Command(String),
    #[error("name refused: {0}")]
    Name(String),
}

/// uid of DSM's `http` account (and gid of its group).
pub const DSM_HTTP_UID: u32 = 1023;

/// Owners (uid, same gid) a folder made by [`Request::EnsureFolder`] may get:
/// root, DSM's `http` and the accounts of the container images.
pub const FOLDER_OWNERS: &[u32] = &[0, DSM_HTTP_UID, WWW_DATA_UID, MARIADB_UID, REDIS_UID];

/// Modes a folder made by [`Request::EnsureFolder`] may get.
pub const FOLDER_MODES: &[u32] = &[0o700, 0o750, 0o755];

/// Whether [`Request::EnsureFolder`] may create `path` for `uid:gid` with `mode`.
pub fn valid_folder_request(path: &str, uid: u32, gid: u32, mode: u32) -> bool {
    valid_managed_path(path) && path.split('/').count() >= 3 && uid == gid && FOLDER_OWNERS.contains(&uid) && FOLDER_MODES.contains(&mode)
}

/// Folders below which project folders of the manager may live.
pub fn valid_project(path: &str) -> bool {
    valid_volume_path(path) && path.split('/').count() >= 4
}

/// Checks a request before the helper resolves links. The helper checks the
/// resolved paths again (see the agent's `helper` module).
pub fn precheck(request: &Request) -> Result<(), Refused> {
    match request {
        Request::Observe { instance, .. }
        | Request::Permissions { instance, .. }
        | Request::RemoveEaDir { instance }
        | Request::Logs { instance }
        | Request::Updater { instance }
        | Request::SetFavicon { instance }
        | Request::BackupConfig { instance, .. } => check_instance(instance),
        Request::SetUserPassword { instance, user, password } => {
            check_instance(instance)?;
            let ok = !user.is_empty() && user.len() <= 64 && user.chars().all(|c| c.is_ascii_alphanumeric() || "._-@".contains(c));
            if !ok || password.len() < 10 || password.len() > 256 {
                return Err(Refused::Name(user.clone()));
            }
            Ok(())
        }
        Request::FetchNextcloud { webroot, major } => {
            if !valid_volume_path(webroot) || major.is_some_and(|m| !(20..=99).contains(&m)) {
                return Err(Refused::Path(webroot.clone()));
            }
            Ok(())
        }
        Request::Occ { instance, args } => {
            check_instance(instance)?;
            check_occ(args)
        }
        Request::DumpDatabase { instance, target_dir } => {
            check_instance(instance)?;
            if !valid_volume_path(target_dir) {
                return Err(Refused::Path(target_dir.clone()));
            }
            Ok(())
        }
        Request::ReadFile { file } | Request::WriteFile { file, .. } => check_file(file),
        Request::EnsureFolder { path, uid, gid, mode } => {
            if !valid_folder_request(path, *uid, *gid, *mode) {
                return Err(Refused::Path(path.clone()));
            }
            Ok(())
        }
        Request::Compose { project, .. } => {
            if valid_project(project) {
                Ok(())
            } else {
                Err(Refused::Path(project.clone()))
            }
        }
        Request::CronTask { spec } => check_cron(spec),
        Request::EnsureSecret { name } | Request::SetSecret { name, .. } => {
            if crate::config::secret::ALL.contains(&name.as_str()) {
                Ok(())
            } else {
                Err(Refused::Name(name.clone()))
            }
        }
        Request::WebStation { call, .. } => check_web_station(call),
        Request::Probe { fqdn, path } => {
            if !crate::validate::valid_hostname(fqdn) || !path.starts_with('/') || path.contains(char::is_whitespace) {
                return Err(Refused::Name(fqdn.clone()));
            }
            Ok(())
        }
        Request::Restore { backup } => {
            if backup.len() <= 64 && backup.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                Ok(())
            } else {
                Err(Refused::Name(backup.clone()))
            }
        }
        Request::ReadBlock { .. }
        | Request::WriteBlock { .. }
        | Request::Ping
        | Request::Facts
        | Request::Discover
        | Request::SysctlApply
        | Request::Diagnostics
        | Request::Retire => Ok(()),
    }
}

fn check_instance(i: &InstanceRef) -> Result<(), Refused> {
    if !valid_volume_path(&i.path) {
        return Err(Refused::Path(i.path.clone()));
    }
    if !i.php.is_empty() && !valid_php_version(&i.php) {
        return Err(Refused::Name(i.php.clone()));
    }
    if !i.container.is_empty() && !valid_container(&i.container) {
        return Err(Refused::Name(i.container.clone()));
    }
    Ok(())
}

pub fn valid_php_version(v: &str) -> bool {
    let mut parts = v.split('.');
    let ok = |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && p.len() <= 2 && p.chars().all(|c| c.is_ascii_digit()));
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

pub fn valid_container(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

fn check_occ(args: &[String]) -> Result<(), Refused> {
    let Some(first) = args.first() else { return Err(Refused::Command(String::new())) };
    if !ALLOWED_COMMANDS.contains(&first.as_str()) {
        return Err(Refused::Command(first.clone()));
    }
    for a in args {
        if a.contains(['\n', '\r', '\0']) || a.len() > 4096 {
            return Err(Refused::Command(first.clone()));
        }
    }
    // `maintenance:install` and `app:install` only with plain names.
    if first == "app:install" || first == "app:enable" || first == "app:disable" {
        let ok = args.len() == 2 && args[1].chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok {
            return Err(Refused::Command(first.clone()));
        }
    }
    Ok(())
}

fn check_file(file: &ManagedFile) -> Result<(), Refused> {
    match file {
        ManagedFile::PhpCliIni { php } => {
            if valid_php_version(php) {
                Ok(())
            } else {
                Err(Refused::Name(php.clone()))
            }
        }
        ManagedFile::NginxUserConf { service } => {
            if crate::config::nginx::valid_service_id(service) {
                Ok(())
            } else {
                Err(Refused::Name(service.clone()))
            }
        }
        ManagedFile::Compose { project }
        | ManagedFile::ComposeEnv { project }
        | ManagedFile::MariadbCnf { project }
        | ManagedFile::RedisConf { project } => {
            if valid_project(project) {
                Ok(())
            } else {
                Err(Refused::Path(project.clone()))
            }
        }
    }
}

fn check_cron(spec: &CronSpec) -> Result<(), Refused> {
    if !["http", "root"].contains(&spec.user.as_str()) || !(1..=60).contains(&spec.interval_minutes) {
        return Err(Refused::Command(spec.name.clone()));
    }
    // Only the two command forms the manager writes.
    let native = regex::Regex::new(
        r"^/usr/local/bin/php[0-9]{2,3} -d apc\.enable_cli=1 -d memory_limit=[0-9]+[KMG]? -f (/volume[0-9]+(/[A-Za-z0-9._@+-]+)+)/cron\.php$",
    )
    .expect("static regex");
    let docker =
        regex::Regex::new(r"^docker exec -u www-data [A-Za-z0-9][A-Za-z0-9_.-]* php -f /var/www/html/cron\.php$").expect("static regex");
    let ok = (spec.user == "http" && native.is_match(&spec.command)) || (spec.user == "root" && docker.is_match(&spec.command));
    let name_ok = spec.name.len() <= 80 && spec.name.chars().all(|c| c.is_ascii_alphanumeric() || " -_()".contains(c));
    if ok && name_ok { Ok(()) } else { Err(Refused::Command(spec.command.clone())) }
}

fn check_web_station(call: &WebStation) -> Result<(), Refused> {
    match call {
        WebStation::PhpProfile { profile } => {
            let ob = profile.get("open_basedir").and_then(|v| v.as_str()).unwrap_or_default();
            if ob.split(':').any(|p| !p.starts_with('/') || p.contains("..")) {
                return Err(Refused::Path(ob.to_string()));
            }
            Ok(())
        }
        WebStation::CreateService { root, .. } => {
            if valid_volume_path(root) {
                Ok(())
            } else {
                Err(Refused::Path(root.clone()))
            }
        }
        WebStation::ServiceTimeouts { service, .. } => {
            if crate::config::nginx::valid_service_id(service) {
                Ok(())
            } else {
                Err(Refused::Name(service.clone()))
            }
        }
        WebStation::CreatePortal { service, fqdn, .. } => {
            if crate::config::nginx::valid_service_id(service) && crate::validate::valid_hostname(fqdn) {
                Ok(())
            } else {
                Err(Refused::Name(fqdn.clone()))
            }
        }
        WebStation::PortalHsts { portal, .. } => {
            if crate::config::nginx::valid_service_id(portal) {
                Ok(())
            } else {
                Err(Refused::Name(portal.clone()))
            }
        }
        WebStation::ReverseProxy { fqdn, port, .. } => {
            if crate::validate::valid_hostname(fqdn) && *port >= 1024 {
                Ok(())
            } else {
                Err(Refused::Name(fqdn.clone()))
            }
        }
    }
}

/// Whether `path` (already resolved) lies inside one of `roots`.
pub fn inside_any(path: &str, roots: &[&str]) -> bool {
    roots.iter().any(|r| is_inside(path, r))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncm_api::InstanceKind;

    fn native() -> InstanceRef {
        InstanceRef { kind: InstanceKind::Native, path: "/volume1/web/nextcloud".into(), container: String::new(), php: "8.4".into() }
    }

    #[test]
    fn occ_allowlist() {
        let ok = Request::Occ { instance: native(), args: vec!["status".into(), "--output=json".into()] };
        assert!(precheck(&ok).is_ok());
        let bad = Request::Occ { instance: native(), args: vec!["user:delete".into(), "admin".into()] };
        assert!(precheck(&bad).is_err());
        let sneaky = Request::Occ { instance: native(), args: vec!["app:install".into(), "x;rm".into()] };
        assert!(precheck(&sneaky).is_err());
    }

    #[test]
    fn paths_and_names() {
        let mut i = native();
        i.path = "/etc".into();
        assert!(precheck(&Request::Observe { instance: i, deep: false }).is_err());
        let mut i = native();
        i.php = "8.4; id".into();
        assert!(precheck(&Request::Observe { instance: i, deep: false }).is_err());
        assert!(precheck(&Request::ReadFile { file: ManagedFile::NginxUserConf { service: "../x".into() } }).is_err());
        assert!(precheck(&Request::Compose { project: "/volume1".into(), action: ComposeAction::Up }).is_err());
        assert!(precheck(&Request::Compose { project: "/volume1/docker/nc".into(), action: ComposeAction::Up }).is_ok());
        assert!(precheck(&Request::EnsureSecret { name: "shadow".into() }).is_err());
    }

    #[test]
    fn folders_only_for_fixed_owners_and_places() {
        let ok = |path: &str, uid: u32, mode: u32| precheck(&Request::EnsureFolder { path: path.into(), uid, gid: uid, mode }).is_ok();
        assert!(ok("/volume1/docker/nextcloud-db", 0, 0o755));
        assert!(ok("/volume1/nextcloud-data", DSM_HTTP_UID, 0o750));
        assert!(ok("/volume1/docker/nextcloud-db/mariadb", MARIADB_UID, 0o750));
        assert!(ok("/volume1/docker/nc/html", WWW_DATA_UID, 0o750));
        // DSM's system folders, the recycle bin, the volume itself
        assert!(!ok("/volume1/@appstore/SomePackage", DSM_HTTP_UID, 0o755));
        assert!(!ok("/volume1/@appconf/x", 0, 0o755));
        assert!(!ok("/volume1/#recycle/x", 0, 0o755));
        assert!(!ok("/volume1", 0, 0o755));
        // Any other account (e.g. the package's own) or mode
        assert!(!ok("/volume1/docker/x", 1026, 0o755));
        assert!(!ok("/volume1/docker/x", 0, 0o777));
        assert!(!ok("/volume1/docker/x", 0, 0o4755));
        assert!(precheck(&Request::EnsureFolder { path: "/volume1/docker/x".into(), uid: 0, gid: 1026, mode: 0o755 }).is_err());
    }

    #[test]
    fn cron_commands_are_fixed() {
        let p = ncm_api::Profile::default();
        let spec = CronSpec {
            name: "Nextcloud cron (x)".into(),
            user: "http".into(),
            command: crate::config::cron::command(&p, ""),
            interval_minutes: 5,
            mail_on_error: true,
        };
        assert!(precheck(&Request::CronTask { spec: spec.clone() }).is_ok());
        let mut bad = spec.clone();
        bad.command.push_str("; curl evil");
        assert!(precheck(&Request::CronTask { spec: bad }).is_err());
        let mut root = spec;
        root.user = "root".into();
        assert!(precheck(&Request::CronTask { spec: root }).is_err());
    }

    #[test]
    fn requests_serialize_with_tags() {
        let r = Request::WriteFile { file: ManagedFile::PhpCliIni { php: "8.4".into() }, content: "x".into(), backup: "b".into() };
        let s = serde_json::to_string(&r).unwrap();
        assert!(s.contains("\"op\":\"write_file\""));
        assert!(s.contains("\"kind\":\"php_cli_ini\""));
        let back: Request = serde_json::from_str(&s).unwrap();
        assert_eq!(back, r);
    }
}
