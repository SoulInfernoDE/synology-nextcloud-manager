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
    /// Only database and Redis: the app must not start before its program
    /// and database are there, or its image installs a new Nextcloud.
    UpServices,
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
    /// `/var/packages/redis/var/redis.conf` (SynoCommunity package)
    RedisPackageConf,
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
    /// With `keep` or `managed`, an existing profile is changed, not
    /// replaced: PHP values outside `managed`, its description and its
    /// switches stay as they are in Web Station. `keep` says so also when
    /// no PHP value changes (only `open_basedir` or an extension).
    PhpProfile {
        profile: serde_json::Value,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        managed: Vec<String>,
        #[serde(default)]
        keep: bool,
    },
    /// Copy a PHP profile under a new name and give it to one service only.
    OwnPhpProfile { service: String, from: String, name: String },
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

/// The Redis an installation uses according to its `config.php`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedisUse {
    /// Name of the installation, for the answer.
    pub name: String,
    /// Host name, address or socket path.
    pub host: String,
    pub port: u16,
    /// App container of the installation; empty for Web Station.
    #[serde(default)]
    pub container: String,
}

/// A change of a service the user runs, as the helper would make it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnChange {
    pub container: String,
    pub file: String,
    /// Empty if the values are there already.
    pub diff: String,
    /// Names exactly this change.
    pub digest: String,
}

/// Time limit of work that must not be cut off halfway: Nextcloud's
/// updater, `occ upgrade` and other long `occ` commands, and the database
/// dump before an update. A large installation can need hours; the limit
/// is only a safety net against a process that never ends.
pub const LONG_WORK_SECONDS: u64 = 24 * 3600;

/// One part of setting an installation up from a move package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveImportPart {
    /// Compare the data folder here with the package's inventory.
    DataCheck,
    /// The manager's stored secrets.
    Secrets,
    /// The manager's project files (compose, `.env`, MariaDB, Redis).
    Project,
    /// The Web Station PHP profile.
    PhpProfile,
    /// PHP's command line settings of the manager.
    PhpCli,
    /// The manager's Apache and kernel blocks.
    Blocks,
    /// The program folder into the webroot.
    Program,
    /// `config/*.php`.
    Config,
    /// The dump into the empty database.
    Database,
    /// Compare the Nextcloud in the app image with the package's.
    AppImage,
    /// List what in the database still names folders of the old NAS.
    Leftovers,
}

/// A request to the helper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Version and sign of life.
    Ping,
    /// Memory, processors, PHP packages, interfaces, volumes.
    Facts,
    /// Find installations; `roots` are folders the user named.
    Discover {
        #[serde(default)]
        roots: Vec<String>,
    },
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
    /// Add `redis` to the extensions Web Station offers for a PHP version
    /// (one entry in the PHP package's `extension_list.json`).
    ListRedisExtension {
        php: String,
        backup: String,
    },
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
        /// Messages marked as done, by key, and when.
        #[serde(default)]
        seen: std::collections::BTreeMap<String, u64>,
    },
    /// The logs the viewer can open, with size and time.
    LogFiles {
        instance: InstanceRef,
    },
    /// One page of a log, the newest entry first; masked without `names`.
    LogRead {
        instance: InstanceRef,
        file: String,
        /// Where the last page stopped.
        #[serde(default)]
        before: Option<u64>,
        #[serde(default)]
        level: u8,
        #[serde(default)]
        search: String,
        #[serde(default)]
        names: bool,
    },
    /// Empty Nextcloud's log, after a packed copy next to it with `backup`.
    LogClear {
        instance: InstanceRef,
        backup: bool,
    },
    /// Delete a copy of Nextcloud's log.
    LogDelete {
        instance: InstanceRef,
        name: String,
    },
    /// Anonymized diagnostic report; answers with its file name.
    Diagnostics,
    /// Remove the helper's DSM task (on uninstall).
    Retire,
    /// Find the Redis servers on the NAS and tell which one Nextcloud may
    /// use and which installation uses which.
    RedisSources {
        #[serde(default)]
        uses: Vec<RedisUse>,
    },
    /// What putting values into the user's own Redis or database would
    /// change. `used` is where the installation reaches it.
    OwnServicePreview {
        kind: crate::own_service::OwnKind,
        used: RedisUse,
        values: crate::own_service::Values,
    },
    /// The same for real: exactly the change `digest` names, with a backup,
    /// and the container starts again.
    OwnServiceApply {
        kind: crate::own_service::OwnKind,
        used: RedisUse,
        values: crate::own_service::Values,
        digest: String,
        backup: String,
    },
    /// Tags of an official image on Docker Hub: the newest ones and those
    /// whose name contains one of `names`.
    ImageTags {
        repo: crate::images::Repo,
        names: Vec<String>,
    },
    /// What another image for an installation's database or Redis container
    /// would change. `used` is where the installation reaches it.
    ServicePreview {
        kind: crate::own_service::OwnKind,
        used: RedisUse,
        image: String,
    },
    /// Loads the image and starts the container with it: exactly the change
    /// `digest` names. `undo`: keep what going back needs (not after a
    /// MariaDB upgrade, whose files cannot go back).
    ServiceApply {
        kind: crate::own_service::OwnKind,
        used: RedisUse,
        image: String,
        digest: String,
        backup: String,
        undo: bool,
    },
    /// Keep the Redis password of an installation's `config.php` as the
    /// secret for a Redis of the user's own, unless one is stored. The
    /// value never leaves the helper.
    TakeRedisPassword {
        instance: InstanceRef,
    },
    /// Add SynoCommunity to Package Center's package sources. Name and
    /// address are fixed in the helper; no other source can be added.
    AddSynoCommunity,
    /// Connect to Redis as the installation's PHP would (as `http`, or in
    /// the app container) and answer `PONG`; the password comes from a
    /// secret through the environment.
    RedisCheck {
        instance: InstanceRef,
        host: String,
        port: u16,
        secret: Option<String>,
        dbindex: u32,
    },
    /// Restart a package after its configuration changed: only `redis`.
    PackageRestart {
        package: String,
    },
    /// Switch off a background job task the manager created (never deleted).
    CronDisable {
        name: String,
    },
    /// Write a move package of an installation into a new folder below
    /// `target_dir`: the clear manifest and the parts encrypted with
    /// `passphrase` (see [`crate::movepkg`]). The passphrase is neither
    /// stored nor returned.
    MoveExport {
        instance: InstanceRef,
        target_dir: String,
        passphrase: String,
        /// Public age key instead of a passphrase (regular backups).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        recipient: String,
        kind: crate::movepkg::PackageKind,
        /// The manager's project folder of the installation, if any.
        #[serde(default)]
        project: String,
        /// The stored target, copied into the package.
        #[serde(default)]
        profile: Option<Box<ncm_api::Profile>>,
    },
    /// Back on the old NAS after a move's final state: maintenance mode off
    /// and the installation's background job tasks on again.
    MoveBack {
        instance: InstanceRef,
    },
    /// Trial imports the helper has on record, finished or not.
    MoveImports,
    /// Tell the administrators through DSM that a regular backup failed.
    /// That a package was made, the helper says by itself.
    NotifyBackupFailed {
        /// Name of the installation.
        name: String,
    },
    /// Tell the administrators through DSM that the regular check found new
    /// problems. Only names of installations and how many, nothing else.
    NotifyProblems {
        names: Vec<String>,
        count: u32,
    },
    /// Remove a trial import: exactly what the helper's own record says the
    /// import made, never the data folder, and only while the installation
    /// is in maintenance mode.
    MoveDiscard {
        instance: InstanceRef,
    },
    /// The clear manifest of a move package and whether its parts are there.
    MovePackageInfo {
        dir: String,
    },
    /// Remove a move package the manager wrote: its known files and the
    /// folder, nothing else.
    MovePackageDelete {
        dir: String,
    },
    /// Open every part of a move package with its passphrase, check it and
    /// answer what it holds, without any secret.
    MoveInspect {
        dir: String,
        passphrase: String,
    },
    /// Append a piece to a file of a move package fetched from another NAS;
    /// `offset` must be the file's current size. The folder is made if it
    /// is missing.
    MovePackageWrite {
        dir: String,
        file: String,
        offset: u64,
        /// The bytes, base64.
        data: String,
    },
    /// Set up one part of an installation from a move package. Folders and
    /// names come from the package and are checked like the manager's own;
    /// nothing that exists here is written over, except what an earlier
    /// import of the same webroot made.
    MoveImport {
        dir: String,
        passphrase: String,
        part: MoveImportPart,
        /// Folders of the old NAS and where they are here.
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        path_map: crate::movepkg::PathMap,
        /// Only with [`MoveImportPart::Database`]: the password of `root` in
        /// the MariaDB 10 package, to make the database and its user.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        database_root_password: String,
    },
    /// A piece of a file of a move package (encrypted parts or manifest).
    MovePackageRead {
        dir: String,
        file: String,
        offset: u64,
        length: u64,
    },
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
    #[error("content refused: {0}")]
    Content(String),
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
        | Request::Logs { instance, .. }
        | Request::LogFiles { instance }
        | Request::LogClear { instance, .. }
        | Request::Updater { instance }
        | Request::SetFavicon { instance }
        | Request::TakeRedisPassword { instance }
        | Request::BackupConfig { instance, .. } => check_instance(instance),
        Request::LogRead { instance, file, level, search, .. } => {
            check_instance(instance)?;
            if crate::logview::valid_file(file) && *level <= 4 && search.len() <= 200 { Ok(()) } else { Err(Refused::Name(file.clone())) }
        }
        Request::LogDelete { instance, name } => {
            check_instance(instance)?;
            if crate::logview::valid_copy(name) { Ok(()) } else { Err(Refused::Name(name.clone())) }
        }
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
        Request::ReadFile { file } => check_file(file),
        Request::WriteFile { file, content, .. } => {
            check_file(file)?;
            crate::config::guard::managed_file(file, content).map_err(|e| Refused::Content(e.0))
        }
        Request::WriteBlock { file, body, .. } => crate::config::guard::block_file(*file, body).map_err(|e| Refused::Content(e.0)),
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
        Request::OwnServicePreview { kind, values, .. } | Request::OwnServiceApply { kind, values, .. } => {
            if crate::own_service::valid_values(*kind, values) {
                Ok(())
            } else {
                Err(Refused::Name(values.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(" ")))
            }
        }
        Request::ImageTags { names, .. } => {
            if names.len() <= 6 && names.iter().all(|n| crate::images::valid_tag(n)) {
                Ok(())
            } else {
                Err(Refused::Name(names.join(" ")))
            }
        }
        Request::ServicePreview { kind, image, .. } | Request::ServiceApply { kind, image, .. } => {
            let wanted =
                if *kind == crate::own_service::OwnKind::Redis { crate::images::Repo::Redis } else { crate::images::Repo::Mariadb };
            if crate::images::parse_ref(image).is_some_and(|(repo, _)| repo == wanted) { Ok(()) } else { Err(Refused::Name(image.clone())) }
        }
        Request::EnsureSecret { name } => {
            if crate::config::secret::ALL.contains(&name.as_str()) {
                Ok(())
            } else {
                Err(Refused::Name(name.clone()))
            }
        }
        Request::SetSecret { name, value } => {
            if !crate::config::secret::ALL.contains(&name.as_str()) || !valid_secret_value(name, value) {
                return Err(Refused::Name(name.clone()));
            }
            Ok(())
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
        Request::RedisCheck { instance, host, port, secret, dbindex } => {
            check_instance(instance)?;
            let host_ok = if host.starts_with('/') {
                *port == 0 && crate::config::guard::redis_socket_allowed(host)
            } else {
                *port > 0 && crate::validate::valid_redis_host(host)
            };
            let secret_ok =
                secret.as_deref().is_none_or(|n| [crate::config::secret::REDIS, crate::config::secret::REDIS_EXTERNAL].contains(&n));
            if host_ok && secret_ok && *dbindex < 16 { Ok(()) } else { Err(Refused::Name(host.clone())) }
        }
        Request::RedisSources { uses } => {
            let ok =
                |u: &RedisUse| u.name.len() <= 255 && u.host.len() <= 1024 && (u.container.is_empty() || valid_container(&u.container));
            if uses.len() <= 64 && uses.iter().all(ok) { Ok(()) } else { Err(Refused::Name("redis uses".into())) }
        }
        Request::Discover { roots } => {
            if roots.len() <= 8 && roots.iter().all(|r| valid_volume_path(r)) {
                Ok(())
            } else {
                Err(Refused::Path(roots.join(":")))
            }
        }
        Request::PackageRestart { package } => {
            if package == "redis" {
                Ok(())
            } else {
                Err(Refused::Name(package.clone()))
            }
        }
        Request::CronDisable { name } => {
            if crate::config::cron::is_manager_task(name) {
                Ok(())
            } else {
                Err(Refused::Name(name.clone()))
            }
        }
        Request::MoveExport { instance, target_dir, passphrase, recipient, kind, project, .. } => {
            check_instance(instance)?;
            if !crate::validate::valid_managed_path(target_dir) || target_dir.split('/').count() < 3 {
                return Err(Refused::Path(target_dir.clone()));
            }
            if is_inside(target_dir, &instance.path) || (!project.is_empty() && !valid_project(project)) {
                return Err(Refused::Path(target_dir.clone()));
            }
            let key_ok = if recipient.is_empty() {
                crate::movepkg::valid_passphrase(passphrase)
            } else {
                // Never both, and never the final state of a move.
                passphrase.is_empty() && crate::movepkg::recipient_form(recipient) && *kind == crate::movepkg::PackageKind::Trial
            };
            if !key_ok {
                return Err(Refused::Content("passphrase".into()));
            }
            Ok(())
        }
        Request::MoveImport { path_map, .. } if !crate::movepkg::valid_path_map(path_map) => Err(Refused::Path("path map".into())),
        Request::MoveImport { part, database_root_password, .. }
            if !crate::movepkg::valid_database_password(database_root_password)
                || (!database_root_password.is_empty() && *part != MoveImportPart::Database) =>
        {
            Err(Refused::Content("database password".into()))
        }
        Request::MoveImport { dir, passphrase, .. } | Request::MoveInspect { dir, passphrase } => {
            if !crate::movepkg::valid_package_dir(dir) {
                return Err(Refused::Path(dir.clone()));
            }
            if !crate::movepkg::valid_passphrase(passphrase) {
                return Err(Refused::Content("passphrase".into()));
            }
            Ok(())
        }
        Request::MovePackageWrite { dir, file, data, .. } => {
            if !crate::movepkg::valid_package_dir(dir) || !crate::movepkg::package_file(file) {
                return Err(Refused::Path(format!("{dir}/{file}")));
            }
            // Base64 of at most one write piece.
            if data.is_empty() || data.len() as u64 > crate::movepkg::MAX_WRITE.div_ceil(3) * 4 {
                return Err(Refused::Content("data".into()));
            }
            Ok(())
        }
        Request::MovePackageRead { dir, file, length, .. } => {
            if !crate::movepkg::valid_package_dir(dir) || !crate::movepkg::package_file(file) {
                return Err(Refused::Path(format!("{dir}/{file}")));
            }
            if *length == 0 || *length > crate::movepkg::MAX_CHUNK {
                return Err(Refused::Content("length".into()));
            }
            Ok(())
        }
        Request::MoveBack { instance } | Request::MoveDiscard { instance } => check_instance(instance),
        Request::NotifyBackupFailed { name } => check_shown_name(name),
        Request::NotifyProblems { names, count } => {
            if names.is_empty() || names.len() > 64 || *count == 0 {
                return Err(Refused::Content("count".into()));
            }
            names.iter().try_for_each(|n| check_shown_name(n))
        }
        Request::MovePackageInfo { dir } | Request::MovePackageDelete { dir } => {
            if crate::movepkg::valid_package_dir(dir) {
                Ok(())
            } else {
                Err(Refused::Path(dir.clone()))
            }
        }
        Request::ListRedisExtension { php, .. } => {
            if valid_php_version(php) {
                Ok(())
            } else {
                Err(Refused::Name(php.clone()))
            }
        }
        Request::ReadBlock { .. }
        | Request::MoveImports
        | Request::AddSynoCommunity
        | Request::Ping
        | Request::Facts
        | Request::SysctlApply
        | Request::Diagnostics
        | Request::Retire => Ok(()),
    }
}

/// A name that only appears in a message.
fn check_shown_name(name: &str) -> Result<(), Refused> {
    if name.is_empty() || name.len() > 253 || name.chars().any(char::is_control) {
        return Err(Refused::Name(name.into()));
    }
    Ok(())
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
    let refused = || Err(Refused::Command(first.clone()));
    // Nothing that prints secrets in plain text.
    if args.iter().any(|a| a == "--private" || a.starts_with("--private=")) {
        return refused();
    }
    let names: Vec<&str> = args[1..].iter().map(String::as_str).filter(|a| !a.starts_with('-')).collect();
    let reveals = match first.as_str() {
        // Only the system config, which Nextcloud prints with secrets removed.
        "config:list" => names != ["system"] || args[1..].iter().any(|a| a.starts_with('-') && !a.starts_with("--output=")),
        "config:system:get" => names.is_empty() || names.iter().any(|k| reveals_secret(k)),
        "config:app:get" => names.len() != 2 || reveals_secret(names[1]),
        _ => false,
    };
    if reveals {
        return refused();
    }
    check_occ_placeholders(args)
}

/// Config keys whose values are, or contain, secrets: `occ` must not read
/// them for the agent.
pub fn reveals_secret(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    ["password", "passwd", "secret", "salt", "token", "key", "credential", "private", "smtpname"].iter().any(|s| k.contains(s))
        || ["redis", "redis.cluster", "redis.sentinel", "objectstore", "objectstore_multibucket", "memcached_servers"].contains(&k.as_str())
}

/// Where `occ` arguments may carry secret placeholders. The helper fills
/// them in only here; `config:system:set` of a secret goes to `occ` through
/// standard input (`config:import`), never on the command line.
pub const OCC_SECRETS: &[(&[&str], &str)] = &[
    (&["redis", "password"], crate::config::secret::REDIS),
    (&["redis", "password"], crate::config::secret::REDIS_EXTERNAL),
    (&["mail_smtppassword"], crate::config::secret::SMTP),
];

fn check_occ_placeholders(args: &[String]) -> Result<(), Refused> {
    use crate::config::{SECRET_PREFIX, secret};
    let refused = || Err(Refused::Command(args[0].clone()));
    let with_secret: Vec<&String> = args.iter().filter(|a| a.contains(SECRET_PREFIX)).collect();
    if with_secret.is_empty() {
        return Ok(());
    }
    if with_secret.len() != 1 {
        return refused();
    }
    let arg = with_secret[0].as_str();
    match args[0].as_str() {
        // A documented limit: the installer takes the database password only as an argument.
        "maintenance:install" if arg == format!("--database-pass={}", secret(secret::DB_USER)) => Ok(()),
        "config:system:set" => {
            let keys: Vec<&str> = args[1..].iter().map(String::as_str).filter(|a| !a.starts_with('-')).collect();
            let options_ok = args[1..].iter().filter(|a| a.starts_with('-')).all(|a| a.starts_with("--value=") || a == "--type=string");
            let allowed = OCC_SECRETS.iter().any(|(path, name)| *path == keys.as_slice() && arg == format!("--value={}", secret(name)));
            if allowed && options_ok { Ok(()) } else { refused() }
        }
        _ => refused(),
    }
}

/// Secrets the helper writes into configuration files must stay plain
/// words; only the SMTP password (used by Nextcloud alone) may hold any
/// printable character.
pub fn valid_secret_value(name: &str, value: &str) -> bool {
    if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) || value.contains("@@") {
        return false;
    }
    match name {
        n if n == crate::config::secret::SMTP => true,
        // Goes into the session URL too: only characters that need no escaping there.
        n if n == crate::config::secret::REDIS_EXTERNAL => {
            value.len() <= 128 && value.chars().all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c))
        }
        _ => value.chars().all(|c| c.is_ascii_alphanumeric()),
    }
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
        WebStation::PhpProfile { .. } | WebStation::OwnPhpProfile { .. } => {
            crate::config::guard::web_station(call).map_err(|e| Refused::Content(e.0))
        }
        WebStation::CreateService { root, php_profile, .. } => {
            // A webroot below a shared folder, never the share itself; the
            // helper checks again that it holds a Nextcloud.
            if !valid_volume_path(root) || root.split('/').count() < 4 {
                return Err(Refused::Path(root.clone()));
            }
            if !crate::config::nginx::valid_service_id(php_profile) {
                return Err(Refused::Name(php_profile.clone()));
            }
            crate::config::guard::web_station(call).map_err(|e| Refused::Content(e.0))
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
    fn move_requests_are_checked() {
        use crate::movepkg::PackageKind;
        let export = |target: &str, pass: &str, kind: PackageKind, project: &str| Request::MoveExport {
            instance: native(),
            target_dir: target.into(),
            passphrase: pass.into(),
            recipient: String::new(),
            kind,
            project: project.into(),
            profile: None,
        };
        let pass = "ABCDEF-GHJKMN-PQRSTV-WXYZ01";
        assert!(precheck(&export("/volume1/backup", pass, PackageKind::Trial, "")).is_ok());
        assert!(precheck(&export("/volume2/move", pass, PackageKind::Trial, "/volume1/docker/ncstack")).is_ok());
        for (target, p, kind, project) in [
            ("/volume1/backup", "short", PackageKind::Trial, ""),
            ("/volume1/web/nextcloud", pass, PackageKind::Trial, ""),
            ("/volume1/web/nextcloud/x", pass, PackageKind::Trial, ""),
            ("/volume1/@appstore", pass, PackageKind::Trial, ""),
            ("/volume1", pass, PackageKind::Trial, ""),
            ("/etc", pass, PackageKind::Trial, ""),
            ("/volume1/backup", pass, PackageKind::Trial, "/etc/x"),
        ] {
            assert!(precheck(&export(target, p, kind, project)).is_err(), "{target} {p} {kind:?} {project}");
        }
        assert!(precheck(&Request::MovePackageInfo { dir: "/volume1/backup/ncm-move-17".into() }).is_ok());
        assert!(precheck(&Request::MovePackageDelete { dir: "/volume1/backup/other".into() }).is_err());
        assert!(precheck(&Request::MovePackageDelete { dir: "/volume1/backup".into() }).is_err());
        let dir = "/volume1/backup/ncm-move-17".to_string();
        assert!(precheck(&Request::MoveInspect { dir: dir.clone(), passphrase: pass.into() }).is_ok());
        assert!(precheck(&Request::MoveInspect { dir: dir.clone(), passphrase: "short".into() }).is_err());
        let read = |file: &str, length: u64| Request::MovePackageRead { dir: dir.clone(), file: file.into(), offset: 0, length };
        assert!(precheck(&read("program.tar.age", 4 << 20)).is_ok());
        assert!(precheck(&read("manifest.json", 1)).is_ok());
        for (file, length) in [("program.tar.age", 0), ("program.tar.age", (4 << 20) + 1), ("../etc/shadow", 10), ("other.age", 10)] {
            assert!(precheck(&read(file, length)).is_err(), "{file} {length}");
        }
        let write = |file: &str, data: String| Request::MovePackageWrite { dir: dir.clone(), file: file.into(), offset: 0, data };
        assert!(precheck(&write("config.age", "QUJD".into())).is_ok());
        assert!(precheck(&write("config.age", String::new())).is_err());
        assert!(precheck(&write("config.php", "QUJD".into())).is_err());
        assert!(precheck(&write("config.age", "A".repeat(3 << 20))).is_err());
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
    fn occ_never_reveals_secrets() {
        let occ = |args: &[&str]| precheck(&Request::Occ { instance: native(), args: args.iter().map(|s| (*s).to_string()).collect() });
        for bad in [
            &["config:system:get", "dbpassword"][..],
            &["config:system:get", "passwordsalt"],
            &["config:system:get", "secret"],
            &["config:system:get", "redis"],
            &["config:system:get", "redis", "password"],
            &["config:system:get", "mail_smtppassword"],
            &["config:system:get", "objectstore"],
            &["config:system:get"],
            &["config:app:get", "user_ldap", "ldap_agent_password"],
            &["config:app:get", "oidc", "client_secret"],
            &["config:app:get", "core", "token"],
            &["config:list", "--private"],
            &["config:list", "system", "--private"],
            &["config:list", "system", "--private=1"],
            &["config:list"],
            &["config:list", "user_ldap"],
            &["status", "--private"],
            // Placeholders only where the helper fills them in.
            &["config:system:set", "overwrite.cli.url", "--value=@@NCM_SECRET:db_root_password@@"],
            &["config:system:set", "redis", "password", "--value=@@NCM_SECRET:db_root_password@@", "--type=string"],
            &["config:app:set", "core", "x", "--value=@@NCM_SECRET:redis_password@@"],
            &["user:info", "@@NCM_SECRET:smtp_password@@"],
            &["maintenance:install", "--database-pass=@@NCM_SECRET:db_root_password@@"],
        ] {
            assert!(occ(bad).is_err(), "{bad:?}");
        }
        for good in [
            &["config:system:get", "instanceid"][..],
            &["config:system:get", "trusted_domains", "--output=json"],
            &["config:app:get", "core", "backgroundjobs_mode"],
            &["config:list", "system", "--output=json"],
            &["config:system:set", "redis", "password", "--value=@@NCM_SECRET:redis_password@@", "--type=string"],
            &["config:system:set", "mail_smtppassword", "--value=@@NCM_SECRET:smtp_password@@", "--type=string"],
            &["maintenance:install", "--database-pass=@@NCM_SECRET:db_password@@", "--admin-user=admin"],
        ] {
            assert!(occ(good).is_ok(), "{good:?}");
        }
    }

    #[test]
    fn secrets_set_by_hand() {
        let set = |name: &str, value: &str| precheck(&Request::SetSecret { name: name.into(), value: value.into() });
        assert!(set("smtp_password", "p@ss word!").is_ok());
        assert!(set("redis_password", "abc\nloadmodule /tmp/x.so").is_err());
        assert!(set("redis_password", "a b").is_err());
        assert!(set("redis_password", "Abc123").is_ok());
        assert!(set("smtp_password", "x@@NCM_SECRET:redis_password@@").is_err());
        assert!(set("smtp_password", "").is_err());
    }

    #[test]
    fn web_services_only_for_webroots() {
        let service = |root: &str, profile: &str| {
            precheck(&Request::WebStation {
                call: WebStation::CreateService {
                    root: root.into(),
                    backend: 2,
                    php_profile: profile.into(),
                    display_name: "Nextcloud".into(),
                    timeout: 3600,
                },
                backup: "b".into(),
            })
        };
        let uuid = "123e4567-e89b-42d3-a456-426614174000";
        assert!(service("/volume1/web/nextcloud", uuid).is_ok());
        assert!(service("/volume1/homes", uuid).is_err());
        assert!(service("/volume1", uuid).is_err());
        assert!(service("/volume1/web/nextcloud", "x\"y").is_err());
    }

    #[test]
    fn written_content_is_checked() {
        let write = |file: ManagedFile, content: &str| precheck(&Request::WriteFile { file, content: content.into(), backup: "b".into() });
        assert!(write(ManagedFile::PhpCliIni { php: "8.4".into() }, "allow_url_include = 1\n").is_err());
        assert!(write(ManagedFile::Compose { project: "/volume1/docker/nc".into() }, "services:\n  x:\n    privileged: true\n").is_err());
        let block = |file: BlockFile, body: &str| precheck(&Request::WriteBlock { file, body: body.into(), backup: "b".into() });
        assert!(block(BlockFile::ApacheUserConf, "ErrorLog \"|/bin/sh\"\n").is_err());
        assert!(block(BlockFile::Sysctl, "kernel.core_pattern = |/tmp/x\n").is_err());
        assert!(block(BlockFile::Sysctl, "vm.overcommit_memory = 1\n").is_ok());
        let mut profile = serde_json::json!({ "profile_name": "Nextcloud", "php_settings": { "memory_limit": "1G" } });
        let call = |p: &serde_json::Value| {
            precheck(&Request::WebStation {
                call: WebStation::PhpProfile { profile: p.clone(), managed: Vec::new(), keep: false },
                backup: "b".into(),
            })
        };
        assert!(call(&profile).is_ok());
        profile["php_settings"]["auto_prepend_file"] = "data://text/plain;base64,PD9waHA=".into();
        assert!(call(&profile).is_err());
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
