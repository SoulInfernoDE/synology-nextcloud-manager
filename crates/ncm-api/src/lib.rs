//! Types of the agent's HTTP/JSON API, version 1.
//!
//! The API is the contract between the agent on the NAS and every client: the
//! DSM window, the desktop and Android apps and other apps that embed the
//! views. Within a major version fields are only added, never removed or
//! renamed; clients ignore fields they do not know.
//!
//! All JSON uses `snake_case`. Texts for people are never part of an answer:
//! answers carry message keys and arguments, the clients translate them with
//! their locale catalogs.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Major version of the API; part of every path (`/api/v1/...`).
pub const API_VERSION: u32 = 1;
/// Minor version: grows when fields or endpoints are added.
pub const API_MINOR: u32 = 4;

macro_rules! schema {
    ($($item:item)*) => {
        $(
            #[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
            $item
        )*
    };
}

pub mod profile;

pub use profile::*;

/// Names the manager's DSM package may have: the package of the project's
/// releases and the one of SynoCommunity. Only one can be installed.
pub const PACKAGES: [&str; 2] = ["NCManager", "manager-for-nextcloud"];

/// Path of a package's gateway below DSM's address.
pub fn gateway(package: &str) -> String {
    format!("/webman/3rdparty/{package}/api.cgi")
}

schema! {

/// An error answer. `code` is stable and machine readable; `message` is a
/// locale key with `args` for the clients' catalogs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
}

/// Answer of `GET /api/v1/info`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub version: String,
    pub api_version: u32,
    pub api_minor: u32,
    pub helper: HelperStatus,
    pub session: SessionInfo,
    pub settings: Settings,
    /// Facts about the NAS the templates are sized for.
    pub system: SystemFacts,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub user: String,
    pub mode: AuthMode,
    /// Unix time until which dangerous actions are allowed without asking
    /// for the password again; 0 if not confirmed.
    pub step_up_until: u64,
    /// The language the client should show, e.g. `de`.
    pub language: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    /// A signed-in DSM session (DSM window or app signed in with DSM).
    DsmSession,
    /// A paired device that signs every request.
    Device,
}

/// State of the root helper (a DSM task that runs as root).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HelperStatus {
    pub state: HelperState,
    pub version: Option<String>,
    /// Unix time of the last sign of life.
    pub last_seen: Option<u64>,
    /// Package Center's wizard sets the helper up, not the manager itself
    /// (the package of SynoCommunity).
    #[serde(default)]
    pub by_package: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelperState {
    /// No DSM task has been set up yet.
    Missing,
    /// Running and answering.
    Ready,
    /// The package was updated and the new helper is not trusted yet: an
    /// administrator has to confirm it again.
    NeedsApproval,
    /// Set up, but it does not answer.
    NotRunning,
}

/// Script and settings for the DSM task that runs the root helper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HelperTask {
    pub task_name: String,
    /// The script DSM stores in the task; it only reads data of the package.
    pub script: String,
    /// SHA-256 of the helper program this script trusts.
    pub trusted_sha256: String,
    /// Whether the program carries a valid release signature. The task
    /// prefers the signature; approving an unsigned program by its hash
    /// trusts whatever the package account put there, so the UI warns.
    #[serde(default)]
    pub signed: bool,
}

/// Facts about the NAS.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SystemFacts {
    pub dsm_version: String,
    pub model: String,
    pub arch: String,
    pub memory_mb: u64,
    pub cpu_cores: u32,
    pub timezone: String,
    /// PHP versions installed as packages, e.g. `8.4`.
    pub php_versions: Vec<String>,
    /// Web Station backend number of each PHP version (`8.4` → 13).
    #[serde(default)]
    pub php_backends: BTreeMap<String, u32>,
    /// Full version of each PHP package (`8.4` → `8.4.28-0052`).
    #[serde(default)]
    pub php_packages: BTreeMap<String, String>,
    pub web_station: bool,
    pub container_manager: bool,
    pub apache24: bool,
    /// SynoCommunity's Redis package.
    #[serde(default)]
    pub redis_package: bool,
    /// Synology's MariaDB 10 package.
    #[serde(default)]
    pub mariadb10_package: bool,
    /// Network interfaces, e.g. `eth0`, `ovs_eth0`, `bond0`.
    pub interfaces: Vec<String>,
    pub volumes: Vec<VolumeInfo>,
    /// DSM's name for its time zone group, e.g.
    /// `(GMT+01:00) Amsterdam, Berlin, Rome, Stockholm, Vienna`.
    #[serde(default)]
    pub timezone_label: String,
    /// IANA zones of that group, e.g. `Europe/Berlin`, `Europe/Vienna`.
    #[serde(default)]
    pub timezone_group: Vec<String>,
    /// Current rules (POSIX TZ string) of the zones involved, filled in by
    /// the agent; zones with the same rule are treated as the same.
    #[serde(default)]
    pub timezone_rules: BTreeMap<String, String>,
    /// Port of DSM's own HTTPS; 0 if not known.
    #[serde(default)]
    pub dsm_https_port: u16,
    /// Host name DSM is reached at from the internet, as set in DSM
    /// (external access or DDNS), with the port if it is not the usual one.
    #[serde(default)]
    pub external_address: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VolumeInfo {
    pub path: String,
    pub filesystem: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
    pub ssd: bool,
}

/// Settings of the manager itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Paired devices and app sign-ins; off by default.
    pub remote_access: bool,
    /// Hours between automatic drift checks; 0 = never.
    pub drift_check_hours: u32,
    /// Days a paired device stays valid without use.
    pub device_lifetime_days: u32,
    /// Address of DSM from the internet, e.g. `https://nas.example.com:5001`,
    /// for apps that are not in the local network. `None`: what DSM has as
    /// its external address; empty: none.
    #[serde(default)]
    pub internet_address: Option<String>,
}

/// How an app reaches this NAS: the local network first, then the internet.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionInfo {
    /// Addresses of DSM in the local network, best first.
    pub local: Vec<String>,
    /// Address from the internet, if there is one.
    pub internet: Option<String>,
    /// SHA-256 of the certificates DSM shows at these addresses.
    pub pins: Vec<String>,
}


/// How a Nextcloud runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstanceKind {
    /// Web Station with PHP-FPM.
    Native,
    /// The official image or a similar one, in Container Manager.
    Docker,
    /// Nextcloud All-in-One: managed by its own master container, shown only.
    Aio,
}

/// A Nextcloud installation the agent knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstanceSummary {
    pub id: String,
    pub kind: InstanceKind,
    pub name: String,
    /// Webroot (native) or project folder (Docker).
    pub path: String,
    pub version: Option<String>,
    pub maintenance: bool,
    /// The installation was found but not adopted yet: nothing will be changed.
    pub adopted: bool,
    pub health: Health,
    pub counts: FindingCounts,
    /// Unix time of the last check.
    pub checked_at: Option<u64>,
    /// The installation moved to another NAS (final state made): it stays in
    /// maintenance mode here and the manager changes nothing until it is
    /// brought back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_at: Option<u64>,
    /// Set up by a trial import: it can be discarded
    /// (`POST /api/v1/instances/{id}/move-discard`).
    #[serde(default)]
    pub trial: bool,
}

/// Traffic light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    Unknown,
    Good,
    Attention,
    Problem,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingCounts {
    pub critical: u32,
    pub warning: u32,
    pub info: u32,
    pub ok: u32,
}

/// Groups in the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Performance,
    Database,
    Security,
    Logs,
    AfterUpdate,
    Expert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Ok,
    Info,
    Warning,
    Critical,
}

/// One result of a check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// Stable id of the rule, e.g. `php.output_buffering`.
    pub id: String,
    pub group: Group,
    pub severity: Severity,
    /// Locale key of the title; the explanation is `<key>-why`.
    pub title: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
    /// The current value, if it is not secret.
    pub current: Option<String>,
    /// The wanted value.
    pub wanted: Option<String>,
    /// Whether the manager can fix it.
    pub fixable: bool,
    /// Fixing needs the password again.
    pub needs_step_up: bool,
    /// The installation is as the user set it, which differs from the
    /// manager's recommendation: a note, not a warning.
    #[serde(default)]
    pub own_choice: bool,
    /// Settings of the settings page this check is about: fixing it means
    /// taking the recommendation of these settings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<String>,
    /// What to do where the manager changes nothing itself. An open finding
    /// has this or a fix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<Guide>,
    /// Container of the user's own this is about: the manager can put the
    /// values of the guide in on request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_service: Option<String>,
}

/// How a person solves something the manager does not change itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guide {
    /// Locale key of the text.
    pub text: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
    /// Lines to copy: commands or configuration.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub snippets: Vec<Snippet>,
    /// A page of the app that helps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// Locale key: why the manager cannot put the lines in itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Lines to copy; `title` is the locale key that says where they go.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub title: String,
    pub text: String,
}

/// Detail of one installation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstanceDetail {
    pub summary: InstanceSummary,
    pub observed: Option<Observed>,
    pub profile: Option<Profile>,
    pub findings: Vec<Finding>,
    /// The database and cache project carries the manager's marker.
    #[serde(default)]
    pub project_managed: bool,
}

/// What the agent read from the system. Secrets are never part of it: they
/// show up as `true` (set) or `false` (not set).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Observed {
    pub nextcloud_version: Option<String>,
    pub php_version: Option<String>,
    pub installed: bool,
    pub maintenance: bool,
    pub needs_db_upgrade: bool,
    pub webroot: String,
    pub datadirectory: Option<String>,
    /// System config values from `occ config:list system` (sensitive ones removed).
    pub system_config: BTreeMap<String, serde_json::Value>,
    /// App config values that matter here, as `app.key`.
    pub app_config: BTreeMap<String, String>,
    pub apps_enabled: Vec<String>,
    /// Names of the secrets and whether they are set.
    pub secrets: BTreeMap<String, bool>,
    /// Effective PHP settings of the web server (FPM profile).
    pub php_fpm: BTreeMap<String, String>,
    /// Settings of the PHP command line (`occ`, `cron.php`).
    pub php_cli: BTreeMap<String, String>,
    pub php_extensions_fpm: Vec<String>,
    pub php_extensions_cli: Vec<String>,
    /// The ini files PHP's command line reads, in the order it reads them;
    /// `None` when not looked at yet (a check of an older version).
    #[serde(default)]
    pub php_cli_files: Option<Vec<CliIni>>,
    /// Whether `extension_list.json` of the PHP package lists `redis`.
    pub redis_in_extension_list: Option<bool>,
    pub open_basedir: Option<String>,
    pub fpm: Option<FpmSettings>,
    pub web_service: Option<WebServiceInfo>,
    /// The Web Station PHP profile as stored (secrets masked): what a
    /// change keeps besides the values the manager writes.
    #[serde(default)]
    pub web_profile: Option<serde_json::Value>,
    pub portal: Option<PortalInfo>,
    pub database: Option<DatabaseInfo>,
    pub redis: Option<RedisInfo>,
    pub cron_task: Option<CronTaskInfo>,
    pub background_mode: Option<String>,
    /// Unix time of the last cron run.
    pub last_cron: Option<u64>,
    pub sysctl: BTreeMap<String, String>,
    /// Lines the manager owns in `/etc/sysctl.conf`.
    pub sysctl_managed: bool,
    /// Kernel values `/etc/sysctl.conf` sets, whoever wrote the lines.
    #[serde(default)]
    pub sysctl_file: BTreeMap<String, String>,
    /// Limits and timeouts the web server's own settings file sets,
    /// whoever wrote them.
    #[serde(default)]
    pub web_conf: BTreeMap<String, String>,
    pub apache_user_conf_managed: bool,
    pub nginx_user_conf_managed: bool,
    pub permissions: Option<PermissionReport>,
    pub eadir_in_webroot: u32,
    pub setup_checks: Vec<SetupCheck>,
    pub integrity_ok: Option<bool>,
    pub db_missing: Vec<String>,
    pub log: Option<LogSummary>,
    pub runtime: Option<RuntimeStats>,
    pub docker: Option<DockerInfo>,
    /// The installation's Redis, if it runs in a container of the user's own.
    #[serde(default)]
    pub own_redis: Option<OwnServiceInfo>,
    /// The same for its database.
    #[serde(default)]
    pub own_database: Option<OwnServiceInfo>,
    /// The containers of its database and Redis and their images.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub service_images: Vec<ServiceImage>,
    /// Newer images for them, within what Nextcloud recommends.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub service_updates: Vec<ServiceUpdate>,
    /// The database did not answer during the check: the kind of error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database_error: Option<String>,
}

/// Which service of an installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceKind {
    Database,
    Cache,
}

/// The container of an installation's database or Redis, and its image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceImage {
    pub service: ServiceKind,
    pub container: String,
    /// As the container was made with it, e.g. `mariadb:11.8`.
    pub image: String,
    /// A container of the manager's project.
    pub managed: bool,
    /// The MariaDB image upgrades its files at the start
    /// (`MARIADB_AUTO_UPGRADE`).
    pub auto_upgrade: bool,
    /// Locale key: why the manager cannot change its image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A newer image for an installation's database or Redis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceUpdate {
    pub service: ServiceKind,
    pub container: String,
    /// Versions, e.g. `11.8.9` and `11.8.10`.
    pub from: String,
    pub to: String,
    /// The image afterwards; the same text if only its content is newer.
    pub image: String,
    pub pull_only: bool,
    /// Another MariaDB series: a backup comes first, and there is no undo.
    pub major: bool,
    /// Locale key: why the manager cannot do it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A container the user runs, whose settings the manager changes only when
/// asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnServiceInfo {
    pub container: String,
    /// Its Compose project; empty if it has none.
    pub project: String,
    /// The file a value goes into.
    pub file: String,
    /// Locale key: why the manager cannot change it.
    pub problem: Option<String>,
}

/// One ini file of PHP's command line: the settings the manager knows and
/// the extensions it loads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliIni {
    pub file: String,
    pub values: BTreeMap<String, String>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebServiceInfo {
    pub id: String,
    pub backend: String,
    pub php_profile: Option<String>,
    #[serde(default)]
    pub php_profile_uuid: Option<String>,
    /// Roots of other Web Station services that use the same PHP profile.
    #[serde(default)]
    pub profile_shared_with: Vec<String>,
    pub connect_timeout: u32,
    pub read_timeout: u32,
    pub send_timeout: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortalInfo {
    pub id: String,
    pub fqdn: String,
    pub https: bool,
    pub hsts: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DatabaseInfo {
    pub kind: String,
    pub version: Option<String>,
    pub socket: Option<String>,
    pub variables: BTreeMap<String, String>,
    /// Largest tables, name and size in bytes.
    pub largest_tables: Vec<(String, u64)>,
    /// Counters of the server since its start.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, u64>,
    /// The counters from which slow queries are counted, if not from the
    /// start: before that, fast ones were counted as well.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counted_from: BTreeMap<String, u64>,
    /// What Nextcloud's own database checks report, and what it means.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub advice: Vec<DatabaseAdvice>,
}

/// A result of Nextcloud's database checks ("Serverinfo").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatabaseAdvice {
    /// Nextcloud's id of the check, e.g. `Slow_query_ratio`.
    pub id: String,
    /// Percent for `Slow_query_ratio`, else per hour.
    pub value: f64,
    pub verdict: DatabaseVerdict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatabaseVerdict {
    /// Every server in use reports it.
    Harmless,
    /// Much for a NAS; matters if Nextcloud is slow.
    High,
    /// Fast queries without an index are counted as slow.
    Unindexed,
    /// Counted before; not any more.
    Earlier,
    /// Queries really are slow.
    Slow,
    /// Too few queries since to say.
    Waiting,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RedisInfo {
    pub version: Option<String>,
    pub socket: Option<String>,
    pub password_set: bool,
    pub used_memory: Option<u64>,
    pub maxmemory: Option<u64>,
    pub policy: Option<String>,
    pub hit_rate: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CronTaskInfo {
    pub name: String,
    pub enabled: bool,
    pub command: String,
    pub interval_minutes: u32,
    pub mail_on_error: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionReport {
    pub webroot_owner: String,
    pub webroot_mode: String,
    pub config_mode: String,
    /// Files readable by everyone (should be 0 when hardened).
    pub world_readable: u32,
    pub hardened: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupCheck {
    pub category: String,
    pub name: String,
    pub severity: String,
    pub description: String,
}

/// Errors in the logs, grouped and anonymized.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogSummary {
    pub groups: Vec<LogGroup>,
    /// Messages marked as done.
    #[serde(default)]
    pub hidden: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogGroup {
    /// `nextcloud`, `apache`, `nginx`, `php-fpm`.
    pub source: String,
    /// Known meaning, e.g. `fpm-socket-missing`; empty if unknown.
    pub kind: String,
    pub level: String,
    /// The message with names, addresses and paths masked.
    pub sample: String,
    pub count: u32,
    /// Time of the oldest and the newest entry.
    #[serde(default)]
    pub first: Option<u64>,
    pub last: Option<u64>,
    /// Entries of the last 24 hours.
    #[serde(default)]
    pub day: u32,
    /// Harmless messages that only look like errors.
    pub harmless: bool,
    /// Names this message, to mark it as done.
    #[serde(default)]
    pub key: String,
    /// `own` for this installation's address, `other` for another website of
    /// the NAS, empty if the log does not say.
    #[serde(default)]
    pub site: String,
    /// Nothing new for a week.
    #[serde(default)]
    pub old: bool,
}

/// The logs the viewer can open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogFiles {
    pub files: Vec<LogFile>,
    /// Why Nextcloud's own log is not there (e.g. `log-missing`), or empty.
    #[serde(default)]
    pub problem: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogFile {
    /// `nextcloud`, `nginx`, `apache`, `php-fpm` or `copy:<file name>`.
    pub id: String,
    /// `nextcloud`, `rotated` (Nextcloud's own second file), `copy`,
    /// `nginx`, `apache`, `php-fpm`.
    pub kind: String,
    pub size: u64,
    pub modified: u64,
}

/// Body of `POST /api/v1/instances/{id}/logs/read`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogReadRequest {
    pub file: String,
    /// `next` of the page before; empty for the newest entries.
    #[serde(default)]
    pub before: Option<u64>,
    /// Lowest level: 0 debug to 4 fatal.
    #[serde(default)]
    pub level: u8,
    #[serde(default)]
    pub search: String,
    /// Names, addresses and paths as they are (needs the password again).
    #[serde(default)]
    pub names: bool,
}

/// A page of a log, the newest entry first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogPage {
    pub entries: Vec<LogLine>,
    /// Where older entries go on; empty at the start of the log.
    #[serde(default)]
    pub next: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    #[serde(default)]
    pub time: Option<u64>,
    /// `debug`, `info`, `warning`, `error`, `fatal`; empty if the line is no entry.
    pub level: String,
    /// The app of Nextcloud that wrote it.
    pub app: String,
    pub message: String,
    pub details: Vec<LogDetail>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogDetail {
    /// `user`, `address`, `request`, `agent`, `place`, `trace`, `version`.
    pub name: String,
    pub value: String,
}

/// Body of `POST /api/v1/instances/{id}/logs/clear`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogClearRequest {
    /// Make a packed copy next to the log first.
    pub backup: bool,
}

/// Body of `POST /api/v1/instances/{id}/logs/seen`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogSeenRequest {
    /// Key of one message; all of them if empty.
    #[serde(default)]
    pub key: Option<String>,
    /// `true`: done, entries up to now count no more. `false`: show all again.
    pub seen: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RuntimeStats {
    pub opcache_used_percent: Option<f64>,
    pub opcache_hit_rate: Option<f64>,
    pub opcache_oom_restarts: Option<u64>,
    pub interned_used_percent: Option<f64>,
    pub apcu_used_percent: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockerInfo {
    pub project: Option<String>,
    pub container: String,
    pub image: String,
    pub running: bool,
}

/// A planned change, shown before it is made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub instance: String,
    pub created_at: u64,
    pub changes: Vec<Change>,
    /// Locale keys of warnings.
    pub warnings: Vec<String>,
    pub needs_step_up: bool,
    /// Nextcloud goes into maintenance mode while the plan runs.
    pub maintenance: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub id: String,
    /// Locale key describing the change.
    pub title: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
    /// What is changed, e.g. `/usr/local/etc/apache24/sites-enabled/user.conf`
    /// or `php-profile:NextCloud`.
    pub target: String,
    /// Unified diff of the text before and after; secrets are masked.
    pub diff: String,
    /// Values in effect that are different afterwards, where the diff of
    /// the file alone does not show what was there before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<Difference>,
}

/// A backup made before a change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    pub id: String,
    pub instance: String,
    pub created_at: u64,
    /// The plan or job this backup belongs to.
    pub reason: String,
    pub items: Vec<String>,
    pub restorable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running,
    /// Stopped at a step and waiting: it can be resumed.
    Paused,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    Pending,
    Running,
    Done,
    Skipped,
    Failed,
}

/// A long operation, run step by step; its state survives restarts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    /// `install`, `update`, `apply`, `restore`, `check`, `discover`, `diagnostics`, `drift`.
    pub kind: String,
    pub instance: Option<String>,
    pub state: JobState,
    pub created_at: u64,
    pub updated_at: u64,
    pub user: String,
    pub steps: Vec<JobStep>,
    /// Locale key of the error, if it failed.
    pub error: Option<ApiError>,
    /// Result of the job, e.g. the id of a new installation or report.
    pub result: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobStep {
    /// Locale key, e.g. `step-maintenance-on`.
    pub key: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
    pub state: StepState,
    /// Output of the step, shortened and masked.
    pub log: String,
}

/// Request to install a new Nextcloud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstallRequest {
    pub profile: Profile,
    /// Name of the first administrator account of Nextcloud.
    pub admin_user: String,
    /// Its password; used once and never stored.
    pub admin_password: String,
    /// Mail address of the administrator, needed for the mail test.
    pub admin_email: Option<String>,
}

/// Request to update Nextcloud.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRequest {
    /// Major version to go to; the next one if empty. Major versions are
    /// never skipped.
    pub target_major: Option<u32>,
    pub backup_database: bool,
    /// Update the images of the database and Redis as well.
    #[serde(default)]
    pub services: bool,
}

/// Information about available updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current: Option<String>,
    pub next_major: Option<u32>,
    pub php_ok: bool,
    pub database_ok: bool,
    pub blockers: Vec<String>,
    /// Newer images for the database and Redis.
    #[serde(default)]
    pub services: Vec<ServiceUpdate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeepRequest {
    /// Key of the setting, e.g. `php.memory_limit`.
    pub key: String,
}

/// Optional body of `POST /api/v1/instances/discover`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DiscoverRequest {
    /// A folder to look at besides the usual places (and its subfolders).
    pub path: Option<String>,
}

/// Body of `POST /api/v1/instances/{id}/plan`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanRequest {
    /// Fix these findings; empty = all fixable findings; `["*"]` = make the
    /// whole system match the profile.
    #[serde(default)]
    pub findings: Vec<String>,
    pub profile: Option<Profile>,
    /// Settings areas to bring to `profile` (the settings page); when set,
    /// `findings` is ignored.
    #[serde(default)]
    pub areas: Vec<SettingsArea>,
    /// Give the installation a PHP profile of its own (a copy of the one it
    /// shares with other websites); nothing else is planned.
    #[serde(default)]
    pub own_php_profile: bool,
    /// A single improvement: the setting keys it takes from `profile`; only
    /// their values change, everything else stays as it is on the NAS.
    #[serde(default)]
    pub only: Vec<String>,
}

/// A group of settings the settings page changes as one plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsArea {
    /// PHP limits, OPcache and time zone.
    Php,
    /// Nextcloud system values (region, maintenance window, log, paths, domains).
    Nextcloud,
    /// Background jobs mode and the DSM task.
    BackgroundJobs,
    /// Redis: source and roles (cache, locking, sessions).
    Redis,
    /// MariaDB server values (buffer pool, connections, isolation, logs).
    Database,
    /// Parts outside Nextcloud: PHP's command line, the web server's
    /// block, kernel values, the DSM task and HSTS.
    System,
}

/// One setting of the settings page: what the installation has, what the
/// user wants, what the manager recommends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingState {
    /// Path in the profile, e.g. `php.memory_limit`.
    pub key: String,
    pub area: SettingsArea,
    /// Observed value; `None` when it cannot be read.
    pub current: Option<String>,
    /// The user's target.
    pub target: String,
    /// The manager's recommendation for this installation.
    pub recommended: String,
    /// The installation has the target.
    pub applied: bool,
    /// The target differs from the recommendation.
    pub own_choice: bool,
    /// The recommendation changed since the target was saved.
    pub recommendation_changed: bool,
    /// How much a difference from the recommendation matters.
    #[serde(default)]
    pub importance: Importance,
    /// The current value is larger than the recommendation (more memory,
    /// more connections): nothing to do while the NAS has the room.
    #[serde(default)]
    pub current_higher: bool,
    /// A Nextcloud value the installation does not set yet: taking the
    /// recommendation removes it from `kept.nextcloud_unset`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unset_key: Option<String>,
    /// The user decided to keep the current value; not offered again until
    /// the recommendation changes.
    #[serde(default)]
    pub kept: bool,
    /// The current value lets a single request take more memory than the
    /// NAS has: larger here is no reason to keep it.
    #[serde(default)]
    pub over_ram: bool,
    /// The installation has what is recommended already, whatever its
    /// target says: nothing to improve.
    #[serde(default)]
    pub in_place: bool,
    /// For a part outside Nextcloud: the single values that are missing or
    /// different. Without any, the part is fine as it is, whoever set it up.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differences: Vec<Difference>,
    /// How to take the recommendation where the manager does not change
    /// this part itself (a database the user runs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<Guide>,
}

/// One value of a part outside Nextcloud that differs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    /// The name in the file, e.g. `vm.overcommit_memory`, or a name with a
    /// translation (`difference-<name>`).
    pub name: String,
    /// What is in effect; `None` when nothing is set.
    pub current: Option<String>,
    pub wanted: String,
    /// The file the value in effect comes from, if it is one of several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// How much a setting that differs from the recommendation matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Importance {
    /// Stability or data safety: changing it is advised.
    Advised,
    /// Speed or room: worth a look.
    #[default]
    Useful,
    /// Taste or convenience: only if wanted.
    Optional,
}

/// Targets, current values and recommendations (`GET …/settings`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsReport {
    pub settings: Vec<SettingState>,
    /// Settings whose target is not applied yet.
    pub not_applied: u32,
    /// The recommended profile (for "back to the recommendation").
    pub recommended: Profile,
    /// The manager may write the database's settings (its own container or
    /// Synology's MariaDB 10 package).
    #[serde(default)]
    pub database_managed: bool,
    /// The target's MariaDB settings as `[mysqld]` lines, for a database the
    /// user runs: to put into its own configuration.
    #[serde(default)]
    pub database_snippet: String,
    /// Container of a database the user runs, when the manager can put the
    /// target into its settings on request.
    #[serde(default)]
    pub database_own: Option<String>,
}

/// A Redis the manager found on the NAS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedisCandidate {
    pub kind: RedisCandidateKind,
    /// Container or package name.
    pub name: String,
    pub host: String,
    pub port: u16,
    pub socket: String,
    /// Whether Nextcloud may use it.
    pub usable: bool,
    /// Locale key: why it must not be used, or what to look out for.
    pub notes: Vec<String>,
    pub version: Option<String>,
    pub running: bool,
    pub password_set: bool,
    /// `maxmemory` in bytes (0 = no limit).
    pub maxmemory: Option<u64>,
    pub policy: Option<String>,
    /// Names of the installations that use it now.
    #[serde(default)]
    pub used_by: Vec<String>,
    /// Compose project of a container.
    #[serde(default)]
    pub project: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedisCandidateKind {
    /// A Redis container of a project the manager created.
    ManagerContainer,
    /// Another Redis container.
    Container,
    /// The SynoCommunity package `redis`.
    Package,
    /// DSM's own cache for its web interface (`synocached`).
    DsmInternal,
    /// The Redis of Virtual Machine Manager.
    VirtualMachineManager,
    /// Some other Redis process.
    Other,
}

/// Redis on the NAS, as `GET /api/v1/redis`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RedisSources {
    pub candidates: Vec<RedisCandidate>,
    /// The SynoCommunity package is installed.
    pub package_installed: bool,
    /// SynoCommunity is one of Package Center's package sources; `None`
    /// when DSM did not answer.
    #[serde(default)]
    pub package_source: Option<bool>,
}

/// Password of an external Redis (`PUT /api/v1/redis/password`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedisPassword {
    pub password: String,
}

/// A move package of an installation: everything but the data folder,
/// encrypted with a passphrase (`GET /api/v1/instances/{id}/move-packages`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovePackage {
    /// Name of the package folder, e.g. `ncm-move-1766000000`.
    pub name: String,
    /// Path of the package folder.
    pub dir: String,
    pub created_at: u64,
    /// `trial` (the installation kept running) or `final`.
    pub kind: String,
    /// Size of all parts in bytes.
    pub size: u64,
    pub nextcloud_version: String,
    /// The folder is there.
    pub exists: bool,
    /// Every part is there with its size.
    pub complete: bool,
    /// Made by the regular configuration backup.
    #[serde(default)]
    pub scheduled: bool,
    /// Opened with a secret key instead of a passphrase.
    #[serde(default)]
    pub public_key: bool,
}

/// The regular configuration backup of an installation
/// (`PUT /api/v1/instances/{id}/backup-plan`): a move package made every
/// few days and encrypted for a public key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupPlan {
    pub enabled: bool,
    /// Folder on a volume below which each backup gets its own folder.
    pub target_dir: String,
    /// Public age key (`age1pq1…`, hybrid post-quantum). Only the secret key, which the manager
    /// does not have, opens the backups.
    pub recipient: String,
    /// Days between two backups (1 to 30).
    pub every_days: u32,
    /// Hour of the day in the NAS's time zone (0 to 23).
    pub hour: u32,
    /// Backups kept; older ones made by this plan are removed (1 to 50).
    pub keep: u32,
}

/// The plan and how it went (`GET /api/v1/instances/{id}/backup-plan`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BackupPlanState {
    #[serde(default)]
    pub plan: Option<BackupPlan>,
    /// Last backup that was made.
    #[serde(default)]
    pub last_at: Option<u64>,
    /// Last attempt.
    #[serde(default)]
    pub last_try: Option<u64>,
    /// Why the last attempt failed.
    #[serde(default)]
    pub last_error: Option<ApiError>,
}

/// A trial import that stopped before it was finished
/// (`GET /api/v1/move/unfinished`); it can be discarded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveUnfinished {
    /// Webroot (native) or project folder (Docker).
    pub path: String,
    pub kind: InstanceKind,
    /// PHP version of a native installation.
    #[serde(default)]
    pub php: String,
}

/// Discard an unfinished import (`POST /api/v1/move/unfinished/discard`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveDiscardRequest {
    pub path: String,
}

/// A new key pair (`POST /api/v1/move/key`): shown once, never stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveKey {
    /// `AGE-SECRET-KEY-PQ-1…`; opens the backups.
    pub secret_key: String,
    /// `age1pq1…`; goes into the plan.
    pub recipient: String,
}

/// Make a move package (`POST /api/v1/instances/{id}/move-packages`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveExportRequest {
    /// Folder on a volume below which the package gets its own folder.
    pub target_dir: String,
    /// Passphrase for the encrypted parts; neither stored nor logged.
    pub passphrase: String,
    /// The final state: maintenance mode on and the background job tasks
    /// off before the package is made; the installation counts as moved.
    #[serde(default)]
    pub final_state: bool,
}

/// A generated passphrase (`POST /api/v1/move/passphrase`); shown once,
/// never stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovePassphrase {
    pub passphrase: String,
}

/// Check a move package on this NAS (`POST /api/v1/move/inspect`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveInspectRequest {
    /// The package folder, e.g. `/volume1/backup/ncm-move-1766000000`.
    pub dir: String,
    /// Passphrase of the package; neither stored nor logged.
    pub passphrase: String,
    /// Folders of the old NAS and where they are here, e.g.
    /// `{"/volume1": "/volume2"}`; the checks use the folders here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub path_map: BTreeMap<String, String>,
}

/// One result of checking a move package against this NAS. `key` is a
/// locale key, `args` its arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveCheck {
    pub key: String,
    pub state: Severity,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
}

/// What a move package holds, without any secret, and whether this NAS can
/// take it (the result of the `move-inspect` job).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MoveInspection {
    /// `trial` or `final`.
    pub kind: String,
    pub created_at: u64,
    pub manager_version: String,
    pub nextcloud_version: String,
    pub php_version: String,
    /// `mysql` or `pgsql`.
    pub database: String,
    pub database_version: String,
    pub dsm_version: String,
    pub architecture: String,
    /// Size of all parts in bytes.
    pub size: u64,
    /// Public host name of the installation.
    pub hostname: String,
    pub webroot: String,
    pub data: String,
    /// The manager's project folder; empty without one.
    pub project: String,
    /// `apache`, `nginx` or `container`.
    pub backend: String,
    /// Port on the loopback address of a container installation's app.
    #[serde(default)]
    pub app_port: u16,
    pub php_profile: String,
    pub hsts: bool,
    pub trusted_domains: Vec<String>,
    /// Names of the secrets in the package (never their values).
    pub secrets: Vec<String>,
    pub config_files: Vec<String>,
    pub project_files: Vec<String>,
    pub blocks: Vec<String>,
    pub cron_tasks: Vec<String>,
    /// Apps enabled and disabled.
    pub apps: u64,
    pub program_files: u64,
    pub program_bytes: u64,
    pub program_links: u64,
    /// Entries of the program archive the import would refuse.
    pub program_refused: u64,
    pub database_bytes: u64,
    pub data_folders: u64,
    pub data_files: u64,
    pub data_bytes: u64,
    /// The data folder held Nextcloud's marker file.
    pub data_marker: bool,
    pub checks: Vec<MoveCheck>,
    /// The stored target of the installation (placeholders, no secrets).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<Box<Profile>>,
}

/// Set an installation up from a move package on this NAS
/// (`POST /api/v1/move/import`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveImportRequest {
    pub dir: String,
    /// Passphrase of the package; neither stored nor logged.
    pub passphrase: String,
    /// Folders of the old NAS and where they are here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub path_map: BTreeMap<String, String>,
    /// Password of `root` in the MariaDB 10 package, to make the database
    /// and its user; empty if both exist already. Neither stored nor logged.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub database_root_password: String,
}

/// An old NAS this NAS is paired with for a move
/// (`GET /api/v1/move/sources`); its key never leaves this NAS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveSource {
    pub id: String,
    /// Host name or address of the old NAS.
    pub host: String,
    /// The account on the old NAS the pairing belongs to.
    pub user: String,
    pub created_at: u64,
    pub expires_at: u64,
}

/// Pair with an old NAS (`POST /api/v1/move/sources`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveSourceRequest {
    /// The pairing code's text (JSON) from the old NAS's window.
    pub pairing: String,
}

/// Copy a package from the old NAS to this one
/// (`POST /api/v1/move/sources/{id}/fetch`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveFetchRequest {
    /// Installation id on the old NAS.
    pub instance: String,
    /// Package name on the old NAS, e.g. `ncm-move-1766000000`.
    pub name: String,
    /// Folder on this NAS below which the package gets its folder.
    pub target_dir: String,
}

/// A piece of a file of a move package
/// (`GET /api/v1/instances/{id}/move-packages/{name}/files/{file}?offset=`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveChunk {
    pub file: String,
    pub offset: u64,
    /// Size of the whole file.
    pub size: u64,
    /// The bytes, base64 (standard alphabet).
    pub data: String,
    /// This piece reaches the end of the file.
    pub eof: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyRequest {
    pub plan: String,
}

/// Result of validating a profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Validation {
    pub ok: bool,
    pub issues: Vec<ValidationIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    /// Path of the field, e.g. `php.post_max_size`.
    pub field: String,
    pub severity: Severity,
    pub message: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
}

/// A template: a starting profile with an explanation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateInfo {
    pub id: TemplateId,
    pub title: String,
    pub description: String,
    pub profile: Profile,
}

/// Entry of the audit log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub time: u64,
    pub user: String,
    /// `dsm_session` or `device:<name>`.
    pub via: String,
    /// Address the request came from.
    pub from: String,
    pub action: String,
    pub target: String,
    pub result: String,
}

/// A paired device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub user: String,
    pub created_at: u64,
    pub last_used: Option<u64>,
    pub expires_at: u64,
    /// The device shows messages of the manager.
    #[serde(default)]
    pub notifications: bool,
}

/// What a message is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// The regular check found something new.
    ProblemsFound,
    /// A regular backup failed.
    BackupFailed,
    /// Someone tried whether messages arrive.
    Test,
}

/// A message for the administrators' devices. The app has the texts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Rises with every message.
    pub id: u64,
    pub time: u64,
    pub kind: MessageKind,
    /// Names of the installations it is about.
    pub names: Vec<String>,
    /// How many problems, for `problems_found`.
    pub count: u32,
}

/// Messages on the calling device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushInfo {
    /// Key of this NAS (P-256, SEC1 uncompressed, base64url) the device
    /// subscribes to.
    pub key: String,
    pub active: bool,
    /// Id of the newest message.
    pub latest: u64,
}

/// Switches messages on for the calling device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushRequest {
    /// Registration token of Google's push service on the device.
    pub token: String,
}

/// Answer of `POST /api/v1/devices/pairing`: shown as QR code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingOffer {
    /// Payload of the QR code (JSON of [`PairingPayload`]).
    pub qr: String,
    pub code: String,
    pub expires_at: u64,
}

/// Content of the pairing QR code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingPayload {
    /// Version of the payload.
    pub v: u32,
    /// Address of the API, e.g. `https://nas.example.com:5001/webman/3rdparty/NCManager/api.cgi`.
    pub url: String,
    /// SHA-256 of the certificate (DER), lower-case hex.
    pub pin: String,
    /// One-time code.
    pub code: String,
    /// All addresses to try in this order (local network, then internet);
    /// empty from versions before 0.6.12: only `url`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addresses: Vec<String>,
    /// More certificates, where DSM shows another one at an address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<String>,
}

/// Request of a device to pair (unauthenticated, protected by the code).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairRequest {
    pub code: String,
    pub name: String,
    /// Public key (P-256, SEC1 uncompressed, base64url).
    pub public_key: String,
    /// `move` for another NAS that fetches a move package: the pairing
    /// lasts seven days at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairAnswer {
    pub device_id: String,
    pub user: String,
    pub expires_at: u64,
}

/// Confirm the password (and 2-step code) before dangerous actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepUpRequest {
    pub password: String,
    pub otp: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepUpAnswer {
    pub until: u64,
}

/// A diagnostic report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticReport {
    pub id: String,
    pub created_at: u64,
    pub size: u64,
    /// The check against all raw values found nothing.
    pub verified: bool,
    pub file_name: String,
}

/// Result of the last drift check.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DriftReport {
    pub checked_at: u64,
    /// DSM version at the check; a change triggers a full check.
    pub dsm_version: String,
    pub php_packages: BTreeMap<String, String>,
    pub instances: BTreeMap<String, Vec<Finding>>,
}

}

impl Default for Settings {
    fn default() -> Self {
        Self { remote_access: false, drift_check_hours: 6, device_lifetime_days: 90, internet_address: None }
    }
}

impl ApiError {
    pub fn new(code: &str, message: &str) -> Self {
        Self { code: code.into(), message: message.into(), args: BTreeMap::new() }
    }

    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<String>) -> Self {
        self.args.insert(key.into(), value.into());
        self
    }
}

impl FindingCounts {
    pub fn add(&mut self, severity: Severity) {
        match severity {
            Severity::Critical => self.critical += 1,
            Severity::Warning => self.warning += 1,
            Severity::Info => self.info += 1,
            Severity::Ok => self.ok += 1,
        }
    }

    pub fn health(&self) -> Health {
        if self.critical > 0 {
            Health::Problem
        } else if self.warning > 0 {
            Health::Attention
        } else if self.ok + self.info > 0 {
            Health::Good
        } else {
            Health::Unknown
        }
    }
}

impl JobState {
    pub fn finished(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

/// Paths of the API, relative to the API base.
pub mod paths {
    pub const INFO: &str = "/api/v1/info";
    pub const INSTANCES: &str = "/api/v1/instances";
    pub const DISCOVER: &str = "/api/v1/instances/discover";
    pub const TEMPLATES: &str = "/api/v1/templates";
    pub const VALIDATE: &str = "/api/v1/validate";
    pub const INSTALL: &str = "/api/v1/install";
    pub const JOBS: &str = "/api/v1/jobs";
    pub const AUDIT: &str = "/api/v1/audit";
    pub const DEVICES: &str = "/api/v1/devices";
    pub const PAIRING: &str = "/api/v1/devices/pairing";
    pub const PAIR: &str = "/api/v1/pair";
    pub const CONNECTION: &str = "/api/v1/connection";
    pub const PUSH: &str = "/api/v1/push";
    pub const PUSH_TEST: &str = "/api/v1/push/test";
    pub const PUSH_CHECK: &str = "/api/v1/push/check";
    pub const MESSAGES: &str = "/api/v1/messages";
    pub const STEP_UP: &str = "/api/v1/auth/step-up";
    pub const SETTINGS: &str = "/api/v1/settings";
    pub const HELPER: &str = "/api/v1/helper";
    pub const HELPER_TASK: &str = "/api/v1/helper/task";
    pub const DIAGNOSTICS: &str = "/api/v1/diagnostics";
    pub const DRIFT: &str = "/api/v1/drift";
    pub const BACKUPS: &str = "/api/v1/backups";
    pub const OPENAPI: &str = "/api/v1/openapi.json";
}

/// Headers of the API.
pub mod headers {
    /// Marks requests of the app; browsers cannot add it to cross-site
    /// requests, so it protects against CSRF together with the origin check.
    pub const CLIENT: &str = "x-ncm-client";
    /// Device id of a paired device.
    pub const DEVICE: &str = "x-ncm-device";
    /// Unix time of a signed request.
    pub const TIME: &str = "x-ncm-time";
    /// Random value of a signed request (no replays).
    pub const NONCE: &str = "x-ncm-nonce";
    /// ECDSA P-256 signature (base64url, fixed 64 bytes) over the canonical request.
    pub const SIGNATURE: &str = "x-ncm-signature";
}

/// The text a device signs: method, path with query (e.g.
/// `/api/v1/instances/x/check?deep=true`), time, nonce and the SHA-256 of
/// the body, one per line.
pub fn canonical_request(method: &str, path: &str, time: u64, nonce: &str, body_sha256_hex: &str) -> String {
    format!("NCM1\n{}\n{}\n{}\n{}\n{}", method.to_ascii_uppercase(), path, time, nonce, body_sha256_hex)
}
