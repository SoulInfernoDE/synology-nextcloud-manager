//! The profile: the wanted state of one Nextcloud installation.
//!
//! A profile describes building blocks and values, not commands. Templates
//! give a starting point; every value can be changed. The drift check compares
//! the system against the user's profile, never against a template.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

schema! {

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum TemplateId {
    /// Tried values for a NAS with enough memory (8 GB and more).
    #[default]
    Recommended,
    /// Little memory, e.g. ARM models with 1 or 2 GB.
    Lean,
    /// Many users and devices at the same time.
    ManyUsers,
    /// Started from an existing installation or edited by hand.
    Custom,
}

/// The wanted state of one installation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub template: TemplateId,
    pub runtime: Runtime,
    /// Public host name, e.g. `cloud.example.com`.
    pub hostname: String,
    pub paths: Paths,
    pub php: PhpSettings,
    pub database: DatabaseSettings,
    pub cache: CacheSettings,
    pub nextcloud: NextcloudSettings,
    pub web: WebSettings,
    pub kernel: KernelSettings,
    pub cron: CronSettings,
    pub expert: ExpertSettings,
    /// What an adoption found and keeps as it is until the user takes the
    /// manager's recommendation for it.
    pub kept: Kept,
}

/// Values and parts an adopted installation keeps as found. A new
/// installation and every recommendation have none of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Kept {
    /// PHP-FPM values without a field of their own, as found; an empty
    /// value means the installation does not set it.
    pub php_ini: BTreeMap<String, String>,
    /// `open_basedir` as found; empty: the manager composes it.
    pub open_basedir: String,
    /// Nextcloud values the installation does not set: system keys
    /// (`maintenance_window_start`) and app keys (`app:files.default_quota`).
    #[serde(deserialize_with = "unset_keys")]
    pub nextcloud_unset: Vec<String>,
    /// Leave PHP's command line settings (occ, cron.php) as they are.
    pub leave_php_cli: bool,
    /// Leave the web server's own configuration (Apache or nginx block).
    pub leave_web_conf: bool,
    /// Leave the kernel values (`/etc/sysctl.conf`).
    pub leave_sysctl: bool,
    /// Leave the DSM task for background jobs as it is.
    pub leave_cron: bool,
    /// Leave the settings of database and Redis as they are: the manager's
    /// containers (compose file, MariaDB and Redis settings), the MariaDB 10
    /// package's block and the SynoCommunity package's block.
    pub leave_containers: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeKind {
    /// Web Station with PHP-FPM.
    Native,
    /// Container Manager project with the official image.
    Docker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebServer {
    Apache,
    Nginx,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Runtime {
    pub kind: RuntimeKind,
    pub web_server: WebServer,
    /// PHP package version for native installations, e.g. `8.4`.
    pub php_version: String,
    /// Name of the Web Station PHP profile.
    pub php_profile: String,
    /// Image of the Docker variant with a fixed major version, e.g. `nextcloud:35-apache`.
    pub image: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paths {
    /// Webroot (native) or folder with the program files (Docker).
    pub webroot: String,
    /// Data folder; outside the webroot.
    pub data: String,
    /// Folder for the database files (Docker containers).
    pub database: String,
    /// Folder for the Unix sockets of database and Redis.
    pub sockets: String,
    /// Nextcloud's own log file; empty = in the data folder.
    pub log_file: String,
    /// Folder for temporary files (`tempdirectory`); empty = PHP's default.
    pub temp: String,
    /// Folder for backups before changes and updates.
    pub backups: String,
    /// Container Manager project folder (Docker and database containers).
    pub project: String,
}

/// PHP for the web server (FPM profile) and the command line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhpSettings {
    pub memory_limit: String,
    pub upload_max_filesize: String,
    pub post_max_size: String,
    pub max_execution_time: u32,
    /// -1 = no limit.
    pub max_input_time: i32,
    pub default_socket_timeout: u32,
    /// `off` since Nextcloud 29.0.8 (not `0`).
    pub output_buffering: String,
    pub opcache_memory_mb: u32,
    pub opcache_interned_strings_mb: u32,
    pub opcache_enable_cli: bool,
    pub apcu_shm_size: String,
    pub apcu_enable_cli: bool,
    /// Store PHP sessions in Redis instead of files.
    pub sessions_in_redis: bool,
    /// Empty = take the time zone of DSM.
    pub timezone: String,
    pub fpm: FpmSettings,
    /// Memory limit of `occ` and `cron.php`.
    pub cli_memory_limit: String,
    /// Extensions of the FPM profile.
    pub extensions: Vec<String>,
    /// More folders for `open_basedir` (each must exist).
    pub extra_open_basedir: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FpmSettings {
    /// `dynamic`, `static` or `ondemand`.
    pub mode: String,
    pub max_children: u32,
    pub start_servers: u32,
    pub min_spare_servers: u32,
    pub max_spare_servers: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatabaseKind {
    /// MariaDB in a container of the manager's project (recommended).
    MariadbContainer,
    /// Synology's MariaDB 10 package.
    Mariadb10Package,
    /// PostgreSQL from SynoCommunity.
    PostgresqlPackage,
    /// PostgreSQL in a container.
    PostgresqlContainer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DatabaseSettings {
    pub kind: DatabaseKind,
    /// Image of the container, e.g. `mariadb:11.8`.
    pub image: String,
    /// Connect over the Unix socket (recommended) instead of TCP.
    pub socket: bool,
    pub host: String,
    pub port: u16,
    pub name: String,
    pub user: String,
    pub buffer_pool_size: String,
    pub log_file_size: String,
    pub log_buffer_size: String,
    pub max_connections: u32,
    pub max_allowed_packet: String,
    pub transaction_isolation: String,
    pub binlog: bool,
    pub binlog_expire_days: u32,
    pub slow_log: bool,
    pub tmp_table_size: String,
    pub character_set: String,
    pub collation: String,
    /// Empty = take the time zone of DSM.
    pub timezone: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheKind {
    /// Redis in a container of the manager's project (recommended).
    RedisContainer,
    /// Redis package from SynoCommunity.
    RedisPackage,
    /// A Redis the user runs elsewhere (host and port or a socket).
    RedisExternal,
    /// Only APCu: no shared cache and file locking in the database.
    ApcuOnly,
}

/// Where an external Redis listens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RedisEndpoint {
    /// Host name or address; empty when a socket is used.
    pub host: String,
    pub port: u16,
    /// Unix socket; wins over host and port.
    pub socket: String,
    /// Redis wants a password (stored as the secret `redis_external_password`).
    pub password: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CacheSettings {
    pub kind: CacheKind,
    pub image: String,
    pub socket: bool,
    /// Memory for the cache, e.g. `512mb`; `0` = no limit.
    pub maxmemory: String,
    /// What Redis does when the memory is full.
    pub maxmemory_policy: String,
    pub tcp_backlog: u32,
    /// Redis database for PHP sessions (separate from the cache).
    pub session_db: u32,
    /// Local cache (`memcache.local`) in Redis instead of APCu. APCu is
    /// faster on a single server; Redis shares it with other processes.
    pub local_in_redis: bool,
    /// Shared cache (`memcache.distributed`) in Redis.
    pub distributed: bool,
    /// File locking (`memcache.locking`) in Redis; off = in the database.
    pub locking: bool,
    /// Redis database number for Nextcloud's cache and locks.
    pub dbindex: u32,
    /// Own project folder for the Redis container when the database
    /// project does not belong to the manager; empty = the main project.
    pub project: String,
    /// The Redis of kind `redis_external`.
    pub external: RedisEndpoint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NextcloudSettings {
    pub trusted_domains: Vec<String>,
    /// Exactly the proxy in front of Nextcloud: `127.0.0.1` native, the
    /// gateway of the project network for Docker.
    pub trusted_proxies: Vec<String>,
    pub overwrite_protocol: String,
    pub default_phone_region: String,
    pub default_language: String,
    pub default_locale: String,
    /// Hour (UTC) when heavy background jobs may run.
    pub maintenance_window_start: u32,
    /// 0 debug … 4 fatal; 2 = warnings.
    pub loglevel: u32,
    /// Rotate the log at this size (bytes).
    pub log_rotate_size: u64,
    pub mail: Option<MailSettings>,
    pub sharing: SharingSettings,
    pub retention: RetentionSettings,
    /// App bundles to enable: `groupware`, `security`, `media`.
    pub app_bundles: Vec<String>,
    /// Use the PNG favicon (Synology's ImageMagick draws no SVG).
    pub png_favicon: bool,
    /// How background jobs run: `cron` (DSM task), `webcron` or `ajax`.
    pub background_mode: String,
    /// `overwrite.cli.url`; empty = `https://` and the host name.
    pub overwrite_cli_url: String,
    /// `cache_path` for per-user cache files; empty = in the data folder.
    pub cache_path: String,
    /// Time zone of the log (`logtimezone`); empty = Nextcloud's default (UTC).
    pub log_timezone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MailSettings {
    pub from_address: String,
    pub domain: String,
    pub host: String,
    pub port: u16,
    /// `ssl` or `tls` (STARTTLS), empty = none.
    pub secure: String,
    pub auth: bool,
    pub user: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SharingSettings {
    /// Days until public links expire by default; 0 = no default.
    pub default_expire_days: u32,
    /// Show other users in the share dialog.
    pub user_enumeration: bool,
    /// Profiles visible by default.
    pub profile_enabled_by_default: bool,
    /// Default quota, e.g. `10 GB`; empty = unlimited.
    pub default_quota: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RetentionSettings {
    pub activity_expire_days: u32,
    /// Nextcloud syntax, e.g. `auto` or `auto, 30`.
    pub versions: String,
    pub trashbin: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSettings {
    /// Timeouts of the web service and Apache in seconds.
    pub timeout_seconds: u32,
    pub hsts: bool,
    /// nginx: seconds without data before an upload is cut.
    pub client_body_timeout: u32,
    /// Apache: concurrent requests (multiple of 32 with the worker MPM).
    pub max_request_workers: u32,
    /// Redirect `/favicon.ico` and touch icons to Nextcloud's theming app.
    pub favicon_redirects: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KernelSettings {
    /// Only keys listed here are written to `/etc/sysctl.conf`.
    pub values: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CronSettings {
    pub interval_minutes: u32,
    pub mail_on_error: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct ExpertSettings {
    /// Extra PHP ini lines `key = value` for FPM and CLI.
    pub php_ini: BTreeMap<String, String>,
    /// Extra Nextcloud system config values (JSON).
    pub system_config: BTreeMap<String, serde_json::Value>,
}

}

/// Up to 0.6.4 how long activities are kept counted as an app value, which
/// Nextcloud never reads; it is a system value.
fn unset_keys<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let keys = Vec::<String>::deserialize(d)?;
    Ok(keys.into_iter().map(|k| if k == "app:activity.activity_expire_days" { "activity_expire_days".into() } else { k }).collect())
}

impl Kept {
    /// Whether a Nextcloud value (system key or `app:<app>.<key>`) stays unset.
    pub fn unset(&self, key: &str) -> bool {
        self.nextcloud_unset.iter().any(|k| k == key)
    }
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            template: TemplateId::Recommended,
            runtime: Runtime::default(),
            hostname: String::new(),
            paths: Paths::default(),
            php: PhpSettings::default(),
            database: DatabaseSettings::default(),
            cache: CacheSettings::default(),
            nextcloud: NextcloudSettings::default(),
            web: WebSettings::default(),
            kernel: KernelSettings::default(),
            cron: CronSettings::default(),
            expert: ExpertSettings::default(),
            kept: Kept::default(),
        }
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            kind: RuntimeKind::Native,
            web_server: WebServer::Apache,
            php_version: "8.4".into(),
            php_profile: "Nextcloud".into(),
            image: "nextcloud:35-apache".into(),
        }
    }
}

impl Default for Paths {
    fn default() -> Self {
        Self {
            webroot: "/volume1/web/nextcloud".into(),
            data: "/volume1/nextcloud-data".into(),
            database: "/volume1/docker/nextcloud-db/mariadb".into(),
            sockets: "/volume1/docker/nextcloud-db/sockets".into(),
            log_file: String::new(),
            temp: String::new(),
            backups: "/volume1/docker/nextcloud-db/backups".into(),
            project: "/volume1/docker/nextcloud-db".into(),
        }
    }
}

impl Default for PhpSettings {
    fn default() -> Self {
        Self {
            memory_limit: "1G".into(),
            upload_max_filesize: "16G".into(),
            post_max_size: "16G".into(),
            max_execution_time: 3600,
            max_input_time: 3600,
            default_socket_timeout: 3600,
            output_buffering: "off".into(),
            opcache_memory_mb: 256,
            opcache_interned_strings_mb: 32,
            opcache_enable_cli: true,
            apcu_shm_size: "128M".into(),
            apcu_enable_cli: true,
            sessions_in_redis: true,
            timezone: String::new(),
            fpm: FpmSettings::default(),
            cli_memory_limit: "1G".into(),
            extensions: default_extensions(),
            extra_open_basedir: Vec::new(),
        }
    }
}

/// Extensions Nextcloud needs or recommends, in the names Web Station uses.
pub fn default_extensions() -> Vec<String> {
    [
        "bcmath",
        "bz2",
        "curl",
        "exif",
        "ftp",
        "gd",
        "gmp",
        "iconv",
        "imagick",
        "intl",
        "mysqli",
        "openssl",
        "pdo_mysql",
        "posix",
        "redis",
        "sockets",
        "sodium",
        "sysvsem",
        "zip",
        "zlib",
        "apcu",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect()
}

impl Default for FpmSettings {
    fn default() -> Self {
        Self { mode: "dynamic".into(), max_children: 40, start_servers: 8, min_spare_servers: 4, max_spare_servers: 16 }
    }
}

impl Default for DatabaseSettings {
    fn default() -> Self {
        Self {
            kind: DatabaseKind::MariadbContainer,
            image: "mariadb:11.8".into(),
            socket: true,
            host: "localhost".into(),
            port: 3306,
            name: "nextcloud".into(),
            user: "nextcloud".into(),
            buffer_pool_size: "1G".into(),
            log_file_size: "256M".into(),
            log_buffer_size: "64M".into(),
            max_connections: 300,
            max_allowed_packet: "128M".into(),
            transaction_isolation: "READ-COMMITTED".into(),
            binlog: false,
            binlog_expire_days: 7,
            slow_log: false,
            tmp_table_size: "64M".into(),
            character_set: "utf8mb4".into(),
            collation: "utf8mb4_general_ci".into(),
            timezone: String::new(),
        }
    }
}

impl Default for CacheSettings {
    fn default() -> Self {
        Self {
            kind: CacheKind::RedisContainer,
            image: "redis:8".into(),
            socket: true,
            maxmemory: "1gb".into(),
            // Nextcloud gives file locks and sessions an expiry time too: an
            // evicting policy could drop a lock. A full Redis must say no.
            maxmemory_policy: "noeviction".into(),
            tcp_backlog: 511,
            session_db: 10,
            local_in_redis: false,
            distributed: true,
            locking: true,
            dbindex: 0,
            project: String::new(),
            external: RedisEndpoint::default(),
        }
    }
}

impl Default for RedisEndpoint {
    fn default() -> Self {
        Self { host: String::new(), port: 6379, socket: String::new(), password: false }
    }
}

impl Default for NextcloudSettings {
    fn default() -> Self {
        Self {
            trusted_domains: Vec::new(),
            trusted_proxies: vec!["127.0.0.1".into(), "::1".into()],
            overwrite_protocol: "https".into(),
            default_phone_region: String::new(),
            default_language: String::new(),
            default_locale: String::new(),
            maintenance_window_start: 1,
            loglevel: 2,
            log_rotate_size: 100 * 1024 * 1024,
            mail: None,
            sharing: SharingSettings::default(),
            retention: RetentionSettings::default(),
            app_bundles: Vec::new(),
            png_favicon: true,
            background_mode: "cron".into(),
            overwrite_cli_url: String::new(),
            cache_path: String::new(),
            log_timezone: String::new(),
        }
    }
}

impl Default for MailSettings {
    fn default() -> Self {
        Self {
            from_address: "nextcloud".into(),
            domain: String::new(),
            host: String::new(),
            port: 465,
            secure: "ssl".into(),
            auth: true,
            user: String::new(),
        }
    }
}

impl Default for SharingSettings {
    fn default() -> Self {
        Self { default_expire_days: 30, user_enumeration: false, profile_enabled_by_default: false, default_quota: String::new() }
    }
}

impl Default for RetentionSettings {
    fn default() -> Self {
        Self { activity_expire_days: 90, versions: "auto".into(), trashbin: "auto".into() }
    }
}

impl Default for WebSettings {
    fn default() -> Self {
        Self { timeout_seconds: 3600, hsts: true, client_body_timeout: 300, max_request_workers: 128, favicon_redirects: true }
    }
}

impl Default for KernelSettings {
    fn default() -> Self {
        let mut values = BTreeMap::new();
        values.insert("vm.overcommit_memory".into(), "1".into());
        values.insert("net.core.somaxconn".into(), "65535".into());
        values.insert("net.core.netdev_max_backlog".into(), "2000".into());
        values.insert("net.ipv4.tcp_max_syn_backlog".into(), "2048".into());
        Self { values }
    }
}

impl Default for CronSettings {
    fn default() -> Self {
        Self { interval_minutes: 5, mail_on_error: true }
    }
}
