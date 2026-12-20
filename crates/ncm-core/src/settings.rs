//! The settings page as target state: for each setting what the
//! installation has (observed), what the user wants (the profile, the
//! target) and what the manager recommends for this installation.
//!
//! Saving a target changes nothing on the NAS; a setting whose target the
//! installation does not have yet counts as "not applied" until a plan
//! brings it there. A target that differs from the recommendation is the
//! user's choice: checks then show a note, not a warning.

use std::collections::BTreeMap;

use ncm_api::{DatabaseKind, Importance, Observed, Profile, RuntimeKind, SettingState, SettingsArea, SystemFacts};

use crate::config::{nextcloud, redis};
use crate::units::parse_size;

#[derive(Clone, Copy)]
enum Cmp {
    Text,
    Size,
    Number,
    Zone,
    List,
    /// Colon-separated paths, order does not matter.
    Paths,
}

struct Def {
    key: &'static str,
    area: SettingsArea,
    native_only: bool,
    /// The Nextcloud value it sets, which an adoption may keep unset.
    unset: Option<&'static str>,
    cmp: Cmp,
    target: fn(&Profile, &SystemFacts) -> Option<String>,
    /// What the installation has; the target is given for values that
    /// depend on it (what an adoption would keep).
    current: fn(&Observed, &Profile, &SystemFacts) -> Option<String>,
}

fn sys(o: &Observed, key: &str) -> Option<String> {
    o.system_config.get(key).map(|v| match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    })
}

fn fpm(o: &Observed, key: &str) -> Option<String> {
    o.php_fpm.get(key).cloned()
}

fn redis_in(o: &Observed, key: &str) -> Option<String> {
    Some(sys(o, key).is_some_and(|v| v.contains("Redis")).to_string())
}

fn zone(p: &Profile, f: &SystemFacts) -> Option<String> {
    Some(if p.php.timezone.is_empty() { f.timezone.clone() } else { p.php.timezone.clone() })
}

fn redis_source(p: &Profile) -> String {
    match redis::target(p).filter(|_| redis::in_use(p)) {
        Some(t) if t.is_socket() => t.host,
        Some(t) => format!("{}:{}", t.host, t.port),
        None => "none".into(),
    }
}

fn observed_redis_source(o: &Observed) -> String {
    let uses =
        ["memcache.local", "memcache.distributed", "memcache.locking"].iter().any(|k| sys(o, k).is_some_and(|v| v.contains("Redis")))
            || fpm(o, "session.save_handler").is_some_and(|h| h == "redis");
    let redis = o.system_config.get("redis");
    let host = redis.and_then(|r| r.get("host")).and_then(|h| h.as_str()).unwrap_or_default();
    if !uses || host.is_empty() {
        return "none".into();
    }
    if host.starts_with('/') {
        host.to_string()
    } else {
        let port = redis.and_then(|r| r.get("port")).map(|p| p.as_str().map_or_else(|| p.to_string(), str::to_string)).unwrap_or_default();
        format!("{host}:{port}")
    }
}

const DEFS: &[Def] = &[
    // PHP (Web Station only)
    Def {
        key: "php.memory_limit",
        area: SettingsArea::Php,
        native_only: true,
        unset: Some("php:memory_limit"),
        cmp: Cmp::Size,
        target: |p, _| Some(p.php.memory_limit.clone()),
        current: |o, _, _| fpm(o, "memory_limit"),
    },
    Def {
        key: "php.upload_max_filesize",
        area: SettingsArea::Php,
        native_only: true,
        unset: Some("php:upload_max_filesize"),
        cmp: Cmp::Size,
        target: |p, _| Some(p.php.upload_max_filesize.clone()),
        current: |o, _, _| fpm(o, "upload_max_filesize"),
    },
    Def {
        key: "php.post_max_size",
        area: SettingsArea::Php,
        native_only: true,
        unset: Some("php:post_max_size"),
        cmp: Cmp::Size,
        target: |p, _| Some(p.php.post_max_size.clone()),
        current: |o, _, _| fpm(o, "post_max_size"),
    },
    Def {
        key: "php.max_execution_time",
        area: SettingsArea::Php,
        native_only: true,
        unset: Some("php:max_execution_time"),
        cmp: Cmp::Number,
        target: |p, _| Some(p.php.max_execution_time.to_string()),
        current: |o, _, _| fpm(o, "max_execution_time"),
    },
    Def {
        key: "php.max_input_time",
        area: SettingsArea::Php,
        native_only: true,
        unset: Some("php:max_input_time"),
        cmp: Cmp::Number,
        target: |p, _| Some(p.php.max_input_time.to_string()),
        current: |o, _, _| fpm(o, "max_input_time"),
    },
    Def {
        key: "php.apcu_shm_size",
        area: SettingsArea::Php,
        native_only: true,
        unset: Some("php:apc.shm_size"),
        cmp: Cmp::Size,
        target: |p, _| Some(p.php.apcu_shm_size.clone()),
        current: |o, _, _| fpm(o, "apc.shm_size"),
    },
    Def {
        key: "php.opcache_memory_mb",
        area: SettingsArea::Php,
        native_only: true,
        unset: Some("php:opcache.memory_consumption"),
        cmp: Cmp::Number,
        target: |p, _| Some(p.php.opcache_memory_mb.to_string()),
        current: |o, _, _| fpm(o, "opcache.memory_consumption"),
    },
    Def {
        key: "php.opcache_interned_strings_mb",
        area: SettingsArea::Php,
        native_only: true,
        unset: Some("php:opcache.interned_strings_buffer"),
        cmp: Cmp::Number,
        target: |p, _| Some(p.php.opcache_interned_strings_mb.to_string()),
        current: |o, _, _| fpm(o, "opcache.interned_strings_buffer"),
    },
    Def {
        key: "php.timezone",
        area: SettingsArea::Php,
        native_only: true,
        unset: Some("php:date.timezone"),
        cmp: Cmp::Zone,
        target: zone,
        current: |o, _, _| fpm(o, "date.timezone"),
    },
    Def {
        key: "php.cli_memory_limit",
        area: SettingsArea::Php,
        native_only: true,
        unset: None,
        cmp: Cmp::Size,
        target: |p, _| Some(p.php.cli_memory_limit.clone()),
        current: |o, _, _| o.php_cli.get("memory_limit").cloned(),
    },
    // Nextcloud
    Def {
        key: "nextcloud.default_phone_region",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: Some("default_phone_region"),
        cmp: Cmp::Text,
        target: |p, _| Some(p.nextcloud.default_phone_region.clone()),
        current: |o, _, _| Some(sys(o, "default_phone_region").unwrap_or_default()),
    },
    Def {
        key: "nextcloud.maintenance_window_start",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: Some("maintenance_window_start"),
        cmp: Cmp::Number,
        target: |p, _| Some(p.nextcloud.maintenance_window_start.to_string()),
        current: |o, _, _| sys(o, "maintenance_window_start"),
    },
    Def {
        key: "nextcloud.loglevel",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: Some("loglevel"),
        cmp: Cmp::Number,
        target: |p, _| Some(p.nextcloud.loglevel.to_string()),
        current: |o, _, _| Some(sys(o, "loglevel").unwrap_or_else(|| "2".into())),
    },
    Def {
        key: "nextcloud.log_rotate_size",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: Some("log_rotate_size"),
        cmp: Cmp::Number,
        target: |p, _| Some(p.nextcloud.log_rotate_size.to_string()),
        current: |o, _, _| Some(sys(o, "log_rotate_size").unwrap_or_else(|| "104857600".into())),
    },
    Def {
        key: "nextcloud.log_timezone",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: Some("logtimezone"),
        cmp: Cmp::Zone,
        target: |p, _| Some(if p.nextcloud.log_timezone.is_empty() { "UTC".into() } else { p.nextcloud.log_timezone.clone() }),
        current: |o, _, _| Some(sys(o, "logtimezone").unwrap_or_else(|| "UTC".into())),
    },
    Def {
        key: "paths.temp",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: Some("tempdirectory"),
        cmp: Cmp::Text,
        target: |p, _| Some(p.paths.temp.clone()),
        current: |o, _, _| Some(sys(o, "tempdirectory").unwrap_or_default()),
    },
    Def {
        key: "nextcloud.cache_path",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: Some("cache_path"),
        cmp: Cmp::Text,
        target: |p, _| Some(p.nextcloud.cache_path.clone()),
        current: |o, _, _| Some(sys(o, "cache_path").unwrap_or_default()),
    },
    Def {
        key: "nextcloud.overwrite_cli_url",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: Some("overwrite.cli.url"),
        cmp: Cmp::Text,
        target: |p, _| {
            Some(if p.nextcloud.overwrite_cli_url.is_empty() && !p.hostname.is_empty() {
                format!("https://{}", p.hostname)
            } else {
                p.nextcloud.overwrite_cli_url.clone()
            })
        },
        current: |o, _, _| sys(o, "overwrite.cli.url"),
    },
    Def {
        key: "nextcloud.trusted_domains",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: None,
        cmp: Cmp::List,
        target: |p, _| Some(nextcloud::trusted_domains(p).join("\n")),
        current: |o, _, _| {
            o.system_config
                .get("trusted_domains")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("\n"))
        },
    },
    // Background jobs
    Def {
        key: "nextcloud.background_mode",
        area: SettingsArea::BackgroundJobs,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some(nextcloud::background_mode(p).to_string()),
        current: |o, _, _| o.background_mode.clone(),
    },
    Def {
        key: "cron.interval_minutes",
        area: SettingsArea::BackgroundJobs,
        native_only: false,
        unset: None,
        cmp: Cmp::Number,
        target: |p, _| (nextcloud::background_mode(p) == "cron").then(|| p.cron.interval_minutes.to_string()),
        current: |o, _, _| o.cron_task.as_ref().filter(|t| t.enabled).map(|t| t.interval_minutes.to_string()),
    },
    Def {
        key: "nextcloud.sharing.default_quota",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some(p.nextcloud.sharing.default_quota.clone()),
        current: |o, _, _| Some(o.app_config.get("files.default_quota").cloned().unwrap_or_default()),
    },
    // Redis
    Def {
        key: "cache.kind",
        area: SettingsArea::Redis,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some(redis_source(p)),
        current: |o, _, _| Some(observed_redis_source(o)),
    },
    Def {
        key: "cache.locking",
        area: SettingsArea::Redis,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some((redis::in_use(p) && p.cache.locking).to_string()),
        current: |o, _, _| redis_in(o, "memcache.locking"),
    },
    Def {
        key: "cache.distributed",
        area: SettingsArea::Redis,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some((redis::in_use(p) && p.cache.distributed).to_string()),
        current: |o, _, _| redis_in(o, "memcache.distributed"),
    },
    Def {
        key: "cache.local_in_redis",
        area: SettingsArea::Redis,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some((redis::in_use(p) && p.cache.local_in_redis).to_string()),
        current: |o, _, _| redis_in(o, "memcache.local"),
    },
    Def {
        key: "php.sessions_in_redis",
        area: SettingsArea::Redis,
        native_only: true,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some(redis::sessions(p).to_string()),
        current: |o, _, _| Some(fpm(o, "session.save_handler").is_some_and(|h| h == "redis").to_string()),
    },
    Def {
        key: "cache.maxmemory",
        area: SettingsArea::Redis,
        native_only: false,
        unset: None,
        cmp: Cmp::Size,
        target: |p, _| (redis::in_use(p) && redis::manager_sets_memory(p)).then(|| p.cache.maxmemory.clone()),
        current: |o, _, _| o.redis.as_ref().and_then(|r| r.maxmemory).map(|m| if m == 0 { "0".into() } else { format!("{}mb", m >> 20) }),
    },
    Def {
        key: "cache.maxmemory_policy",
        area: SettingsArea::Redis,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| (redis::in_use(p) && redis::manager_sets_memory(p)).then(|| p.cache.maxmemory_policy.clone()),
        current: |o, _, _| o.redis.as_ref().and_then(|r| r.policy.clone()),
    },
    Def {
        key: "cache.dbindex",
        area: SettingsArea::Redis,
        native_only: false,
        unset: None,
        cmp: Cmp::Number,
        target: |p, _| redis::in_use(p).then(|| p.cache.dbindex.to_string()),
        current: |o, _, _| {
            o.system_config.get("redis").and_then(|r| r.get("dbindex")).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
        },
    },
    // Database (MariaDB)
    Def {
        key: "database.buffer_pool_size",
        area: SettingsArea::Database,
        native_only: false,
        unset: None,
        cmp: Cmp::Size,
        target: |p, _| mariadb(p).then(|| p.database.buffer_pool_size.clone()),
        current: |o, _, _| var(o, "innodb_buffer_pool_size").map(|v| size(&v)),
    },
    Def {
        key: "database.max_connections",
        area: SettingsArea::Database,
        native_only: false,
        unset: None,
        cmp: Cmp::Number,
        target: |p, _| mariadb(p).then(|| p.database.max_connections.to_string()),
        current: |o, _, _| var(o, "max_connections"),
    },
    Def {
        key: "database.max_allowed_packet",
        area: SettingsArea::Database,
        native_only: false,
        unset: None,
        cmp: Cmp::Size,
        target: |p, _| mariadb(p).then(|| p.database.max_allowed_packet.clone()),
        current: |o, _, _| var(o, "max_allowed_packet").map(|v| size(&v)),
    },
    Def {
        key: "database.transaction_isolation",
        area: SettingsArea::Database,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| mariadb(p).then(|| p.database.transaction_isolation.clone()),
        current: |o, _, _| var(o, "transaction_isolation").or_else(|| var(o, "tx_isolation")),
    },
    Def {
        key: "database.tmp_table_size",
        area: SettingsArea::Database,
        native_only: false,
        unset: None,
        cmp: Cmp::Size,
        target: |p, _| mariadb(p).then(|| p.database.tmp_table_size.clone()),
        current: |o, _, _| var(o, "tmp_table_size").map(|v| size(&v)),
    },
    Def {
        key: "database.binlog",
        area: SettingsArea::Database,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| mariadb(p).then(|| p.database.binlog.to_string()),
        current: |o, _, _| var(o, "log_bin").map(|v| (v == "ON").to_string()),
    },
    Def {
        key: "database.binlog_expire_days",
        area: SettingsArea::Database,
        native_only: false,
        unset: None,
        cmp: Cmp::Number,
        target: |p, _| (mariadb(p) && p.database.binlog).then(|| p.database.binlog_expire_days.to_string()),
        current: |o, _, _| {
            var(o, "binlog_expire_logs_seconds")
                .and_then(|v| v.parse::<u64>().ok())
                .map(|s| (s / 86400).to_string())
                .or_else(|| var(o, "expire_logs_days").and_then(|v| v.parse::<f64>().ok()).map(|d| (d as u64).to_string()))
        },
    },
    Def {
        key: "database.slow_log",
        area: SettingsArea::Database,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| mariadb(p).then(|| p.database.slow_log.to_string()),
        current: |o, _, _| var(o, "slow_query_log").map(|v| (v == "ON").to_string()),
    },
    // Kept as found when adopted
    Def {
        key: "php.output_buffering",
        area: SettingsArea::Php,
        native_only: true,
        unset: Some("php:output_buffering"),
        cmp: Cmp::Text,
        target: |p, _| Some(buffering(&p.php.output_buffering)),
        current: |o, _, _| fpm(o, "output_buffering").map(|v| buffering(&v)),
    },
    Def {
        key: "kept.open_basedir",
        area: SettingsArea::Php,
        native_only: true,
        unset: None,
        cmp: Cmp::Paths,
        target: |p, f| Some(crate::config::php::effective_open_basedir(p, f)),
        current: |o, _, _| o.open_basedir.clone(),
    },
    Def {
        key: "kept.php_ini",
        area: SettingsArea::Php,
        native_only: true,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some(listing(p.kept.php_ini.iter().map(|(k, v)| format!("{k} = {}", if v.is_empty() { "–" } else { v })))),
        current: |o, p, f| {
            Some(listing(
                crate::adopt::kept_as_found(p, o, f).php_ini.iter().map(|(k, v)| format!("{k} = {}", if v.is_empty() { "–" } else { v })),
            ))
        },
    },
    Def {
        key: "kept.nextcloud_unset",
        area: SettingsArea::Nextcloud,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some(listing(p.kept.nextcloud_unset.iter().cloned())),
        current: |o, p, f| Some(listing(crate::adopt::kept_as_found(p, o, f).nextcloud_unset.into_iter())),
    },
    Def {
        key: "kept.leave_php_cli",
        area: SettingsArea::System,
        native_only: true,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some(p.kept.leave_php_cli.to_string()),
        current: |_, p, _| Some(p.kept.leave_php_cli.to_string()),
    },
    Def {
        key: "kept.leave_web_conf",
        area: SettingsArea::System,
        native_only: true,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some(p.kept.leave_web_conf.to_string()),
        current: |_, p, _| Some(p.kept.leave_web_conf.to_string()),
    },
    Def {
        key: "kept.leave_sysctl",
        area: SettingsArea::System,
        native_only: true,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some(p.kept.leave_sysctl.to_string()),
        current: |_, p, _| Some(p.kept.leave_sysctl.to_string()),
    },
    Def {
        key: "kept.leave_cron",
        area: SettingsArea::BackgroundJobs,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| Some(p.kept.leave_cron.to_string()),
        current: |_, p, _| Some(p.kept.leave_cron.to_string()),
    },
    Def {
        key: "web.hsts",
        area: SettingsArea::System,
        native_only: false,
        unset: None,
        cmp: Cmp::Text,
        target: |p, _| (!p.hostname.is_empty()).then(|| p.web.hsts.to_string()),
        current: |o, _, _| o.portal.as_ref().map(|x| x.hsts.to_string()),
    },
];

/// What a single improvement may change, from the setting keys it takes;
/// the rest of the installation stays as it is, even where the stored
/// target says otherwise (the settings page applies those).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Limit {
    /// PHP values of the Web Station profile.
    pub ini: Vec<String>,
    /// The profile's `open_basedir`.
    pub open_basedir: bool,
    /// Nextcloud system values (first part of the key).
    pub nextcloud: Vec<String>,
    /// Nextcloud app values, as `app.key`.
    #[serde(default)]
    pub apps: Vec<String>,
    /// Nextcloud's background job mode.
    pub background: bool,
}

/// Whether a Nextcloud value has a setting of its own.
pub fn is_own_setting(unset_key: &str) -> bool {
    unset_key == "app:core.backgroundjobs_mode" || DEFS.iter().any(|d| d.unset == Some(unset_key))
}

/// The [`Limit`] of the settings `keys`; `stored` is the target before.
pub fn limit(keys: &[String], stored: &Profile) -> Limit {
    let mut l = Limit::default();
    for key in keys {
        if let Some(d) = DEFS.iter().find(|d| d.key == key.as_str())
            && let Some(u) = d.unset
        {
            match u.strip_prefix("php:") {
                Some(ini) => l.ini.push(ini.to_string()),
                None if !u.starts_with("app:") => l.nextcloud.push(u.to_string()),
                None => {}
            }
        }
        match key.as_str() {
            "nextcloud.trusted_domains" => l.nextcloud.push("trusted_domains".into()),
            "nextcloud.background_mode" | "cron.interval_minutes" => l.background = true,
            "nextcloud.sharing.default_quota" => l.apps.push("files.default_quota".into()),
            "kept.open_basedir" => l.open_basedir = true,
            // The manager's values for everything kept as found.
            "kept.php_ini" => l.ini.extend(stored.kept.php_ini.keys().cloned()),
            "kept.nextcloud_unset" => {
                for k in stored.kept.nextcloud_unset.iter().filter(|k| !is_own_setting(k)) {
                    match k.strip_prefix("app:") {
                        Some(app) => l.apps.push(app.to_string()),
                        None => l.nextcloud.push(k.clone()),
                    }
                }
            }
            k if k.starts_with("cache.") || k == "php.sessions_in_redis" => l.ini.extend(
                [
                    "session.save_handler",
                    "session.save_path",
                    "redis.session.locking_enabled",
                    "redis.session.lock_retries",
                    "redis.session.lock_wait_time",
                ]
                .map(String::from),
            ),
            k if k.starts_with("database.") => l.ini.extend(["mysqli.default_socket", "pdo_mysql.default_socket"].map(String::from)),
            _ => {}
        }
    }
    l.ini.sort();
    l.ini.dedup();
    l.nextcloud.sort();
    l.nextcloud.dedup();
    l
}

/// A value an adoption kept unset: a Nextcloud key, or `php:<ini key>`.
fn is_unset(p: &Profile, key: &str) -> bool {
    match key.strip_prefix("php:") {
        Some(ini) => p.kept.php_ini.get(ini).is_some_and(String::is_empty),
        None => p.kept.unset(key),
    }
}

/// `output_buffering` as PHP reports it: off is empty or 0.
fn buffering(v: &str) -> String {
    if v.is_empty() || v == "0" || v.eq_ignore_ascii_case("off") { "off".into() } else { v.to_string() }
}

/// One line per entry, sorted; empty when there is none.
fn listing(items: impl Iterator<Item = String>) -> String {
    let mut v: Vec<String> = items.collect();
    v.sort();
    v.join("\n")
}

fn mariadb(p: &Profile) -> bool {
    matches!(p.database.kind, DatabaseKind::MariadbContainer | DatabaseKind::Mariadb10Package)
}

fn var(o: &Observed, key: &str) -> Option<String> {
    o.database.as_ref().and_then(|d| d.variables.get(key).cloned())
}

/// Bytes as the profile writes sizes (`256M`).
fn size(bytes: &str) -> String {
    bytes.parse::<u64>().map_or_else(|_| bytes.to_string(), crate::units::format_size)
}

/// How much a difference from the recommendation matters on a working
/// installation. Settings that keep data safe or the system stable are
/// worth changing; speed is worth a look; the rest is taste.
pub fn importance(key: &str) -> Importance {
    match key {
        "database.transaction_isolation"
        | "cache.locking"
        | "cache.maxmemory_policy"
        | "nextcloud.background_mode"
        | "php.timezone"
        | "php.cli_memory_limit"
        | "php.output_buffering"
        | "kept.open_basedir" => Importance::Advised,
        "nextcloud.default_phone_region"
        | "nextcloud.maintenance_window_start"
        | "nextcloud.loglevel"
        | "nextcloud.log_rotate_size"
        | "nextcloud.log_timezone"
        | "paths.temp"
        | "nextcloud.cache_path"
        | "nextcloud.overwrite_cli_url"
        | "nextcloud.trusted_domains"
        | "cron.interval_minutes"
        | "cache.dbindex"
        | "database.binlog"
        | "database.binlog_expire_days"
        | "database.slow_log"
        | "kept.nextcloud_unset"
        | "kept.leave_web_conf"
        | "kept.leave_sysctl" => Importance::Optional,
        _ => Importance::Useful,
    }
}

/// Whether `current` is a larger size or number than `recommended`.
fn larger(cmp: Cmp, current: &str, recommended: &str) -> bool {
    let num = |v: &str| match cmp {
        // PHP's -1 and Redis' 0 mean "no limit".
        Cmp::Size if v == "-1" || v == "0" => Some(f64::INFINITY),
        Cmp::Size => parse_size(v).map(|b| b as f64),
        // PHP's -1 for a time means "no limit" too.
        Cmp::Number if v == "-1" => Some(f64::INFINITY),
        Cmp::Number => v.parse::<f64>().ok(),
        _ => None,
    };
    num(current).zip(num(recommended)).is_some_and(|(c, r)| c > r)
}

fn equal(cmp: Cmp, a: &str, b: &str, facts: &SystemFacts) -> bool {
    match cmp {
        Cmp::Text => a == b,
        Cmp::Size => a.eq_ignore_ascii_case(b) || (parse_size(a).is_some() && parse_size(a) == parse_size(b)),
        Cmp::Number => a == b || a.parse::<f64>().ok().zip(b.parse::<f64>().ok()).is_some_and(|(x, y)| (x - y).abs() < f64::EPSILON),
        Cmp::Zone => crate::tz::same(a, b, facts),
        Cmp::Paths => {
            fn set(s: &str) -> Vec<&str> {
                let mut v: Vec<&str> = s.split(':').filter(|x| !x.is_empty()).collect();
                v.sort_unstable();
                v.dedup();
                v
            }
            set(a) == set(b)
        }
        Cmp::List => {
            fn set(s: &str) -> Vec<&str> {
                let mut v: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                v.sort_unstable();
                v.dedup();
                v
            }
            set(a) == set(b)
        }
    }
}

/// The settings of an installation. `seen` holds the recommendations at the
/// time the target was saved (for "recommendation changed").
pub fn states(
    o: &Observed,
    target: &Profile,
    recommended: &Profile,
    facts: &SystemFacts,
    seen: &BTreeMap<String, String>,
    kept_choices: &BTreeMap<String, String>,
) -> Vec<SettingState> {
    let native = target.runtime.kind == RuntimeKind::Native;
    let mut out = Vec::new();
    for d in DEFS {
        if d.native_only && !native {
            continue;
        }
        let Some(mut want) = (d.target)(target, facts) else { continue };
        // A Nextcloud value an adoption kept unset: its target is "not set".
        let unset_key = d.unset.filter(|k| is_unset(target, k)).map(str::to_string);
        if unset_key.is_some() {
            want = String::new();
        }
        let rec = (d.target)(recommended, facts);
        // Nothing to recommend, as for a Redis only the target describes.
        let no_advice = rec.is_none();
        let rec = rec.unwrap_or_default();
        let current = (d.current)(o, target, facts);
        // A PHP value kept unset is applied when the profile does not set
        // it, whatever PHP's default is.
        let unset_in_profile = unset_key
            .as_deref()
            .and_then(|k| k.strip_prefix("php:"))
            .is_some_and(|ini| o.web_profile.as_ref().and_then(|w| w.get("php_settings")).is_some_and(|s| s.get(ini).is_none()));
        let applied = unset_in_profile
            // No quota as target: the one there stays.
            || (d.key == "nextcloud.sharing.default_quota" && want.is_empty())
            || match current.as_deref() {
                Some(c) => equal(d.cmp, c, &want, facts),
                None => unset_key.is_some(),
            };
        // A request ceiling above the NAS's memory is no "more is fine".
        let ram = facts.memory_mb * 1024 * 1024;
        let over_ram = matches!(d.key, "php.memory_limit" | "php.cli_memory_limit")
            && ram > 0
            && current.as_deref().is_some_and(|c| c.trim() == "-1" || parse_size(c).is_some_and(|m| m > ram));
        let current_higher = !over_ram && current.as_deref().is_some_and(|c| larger(d.cmp, c, &rec));
        // An open_basedir that allows every folder the installation needs
        // and has nothing glued together works: the recommendation only
        // tidies it.
        let complete_paths = d.key == "kept.open_basedir"
            && current.as_deref().is_some_and(|c| {
                crate::config::php::open_basedir_missing(c, recommended, facts).is_empty()
                    && crate::config::php::suspicious_open_basedir(c).is_empty()
            });
        // A part left as found is a subject only where it lacks something.
        let part = (want != rec).then(|| crate::parts::differences(d.key, o, target, recommended, facts)).flatten();
        // A value not set whose default is the recommendation already.
        let by_default = unset_key.as_deref().is_some_and(|k| {
            crate::parts::nextcloud_default(k).is_some_and(|v| equal(d.cmp, v, &rec, facts))
                || current.as_deref().is_some_and(|c| !c.is_empty() && equal(d.cmp, c, &rec, facts))
        });
        let in_place = by_default || part.as_ref().is_some_and(Vec::is_empty);
        let differences = part.unwrap_or_default();
        // Only a detail is different: the part does its work.
        let detail = !differences.is_empty()
            && differences.iter().all(|x| matches!(x.name.as_str(), "cron-mail" | "opcache.enable_cli" | "date.timezone"));
        out.push(SettingState {
            key: d.key.into(),
            area: d.area,
            own_choice: !in_place && !no_advice && !equal(d.cmp, &want, &rec, facts),
            recommendation_changed: seen.get(d.key).is_some_and(|s| !equal(d.cmp, s, &rec, facts)),
            // More than recommended is no reason to change a working system.
            importance: if over_ram {
                Importance::Advised
            } else if current_higher || complete_paths || detail {
                Importance::Optional
            } else {
                importance(d.key)
            },
            over_ram,
            guide: None,
            in_place: in_place || current.as_deref().is_some_and(|c| equal(d.cmp, c, &rec, facts)),
            differences,
            current_higher,
            kept: kept_choices.get(d.key).is_some_and(|r| equal(d.cmp, r, &rec, facts)),
            unset_key,
            current,
            target: want,
            recommended: rec,
            applied,
        });
    }
    out
}

/// The recommendations as they are now, to store with a saved target.
pub fn recommendations(target: &Profile, recommended: &Profile, facts: &SystemFacts) -> BTreeMap<String, String> {
    DEFS.iter()
        .filter_map(|d| (d.target)(recommended, facts).or_else(|| (d.target)(target, facts)).map(|v| (d.key.to_string(), v)))
        .collect()
}

/// Checks whose subject is a setting of the page. When the installation has
/// the user's target and that target is the user's own choice, the check
/// becomes a calm note.
pub const FINDING_SETTINGS: &[(&str, &[&str])] = &[
    ("perf.php_memory", &["php.memory_limit"]),
    ("perf.opcache_memory", &["php.opcache_memory_mb"]),
    ("perf.opcache_interned", &["php.opcache_interned_strings_mb"]),
    ("perf.cli_memory", &["php.cli_memory_limit"]),
    ("perf.timezone", &["php.timezone"]),
    ("perf.memcache_redis", &["cache.locking", "cache.distributed"]),
    ("perf.redis_sessions", &["php.sessions_in_redis"]),
    ("perf.redis_memory", &["cache.maxmemory"]),
    ("perf.php_memory_over_ram", &["php.memory_limit"]),
    ("perf.cli_memory_over_ram", &["php.cli_memory_limit"]),
    ("upd.php_cli", &["kept.leave_php_cli"]),
    ("perf.redis_unlimited", &["cache.maxmemory"]),
    ("perf.redis_eviction", &["cache.maxmemory_policy"]),
    ("db.transaction_isolation", &["database.transaction_isolation"]),
    ("db.buffer_pool", &["database.buffer_pool_size"]),
    ("db.binlog_forever", &["database.binlog_expire_days"]),
    ("db.slow_log_noise", &["database.slow_log"]),
    ("perf.output_buffering", &["php.output_buffering"]),
    ("sec.open_basedir_typo", &["kept.open_basedir"]),
    ("sec.open_basedir_data", &["kept.open_basedir"]),
    ("sec.quota_format", &["nextcloud.sharing.default_quota"]),
    ("perf.cli_extensions", &["kept.leave_php_cli"]),
    ("perf.cli_memory", &["kept.leave_php_cli", "php.cli_memory_limit"]),
    ("perf.apache_workers", &["kept.leave_web_conf"]),
    ("upd.apache_conf", &["kept.leave_web_conf"]),
    ("perf.overcommit", &["kept.leave_sysctl"]),
    ("upd.sysctl", &["kept.leave_sysctl"]),
    ("upd.cron_task", &["nextcloud.background_mode", "kept.leave_cron"]),
    ("upd.cron_php", &["kept.leave_cron"]),
    ("upd.cron_mail", &["kept.leave_cron"]),
    ("sec.hsts", &["web.hsts"]),
    ("logs.rotation", &["nextcloud.log_rotate_size"]),
    ("logs.loglevel", &["nextcloud.loglevel"]),
    ("upd.background_mode", &["nextcloud.background_mode"]),
];

/// Whether taking the recommendation of this setting changes something: only
/// then is a button to fix it any use.
pub fn improvable(s: &SettingState, o: &Observed, target: &Profile, recommended: &Profile, facts: &SystemFacts) -> bool {
    !s.applied
        || (s.own_choice && !s.in_place)
        // A part the manager has already, whose values got lost.
        || (s.key.starts_with("kept.leave_") && crate::parts::differences(&s.key, o, target, recommended, facts).is_some_and(|d| !d.is_empty()))
}

/// Turns warnings about settings the user chose on purpose (and that are
/// applied) into notes. `unsafe_keys` are targets the validation calls
/// critical: those stay warnings.
pub fn soften(findings: &mut [ncm_api::Finding], states: &[SettingState], unsafe_keys: &[String]) {
    for f in findings.iter_mut() {
        let Some((_, keys)) = FINDING_SETTINGS.iter().find(|(id, _)| *id == f.id) else { continue };
        let related: Vec<&SettingState> = states.iter().filter(|s| keys.contains(&s.key.as_str())).collect();
        if related.is_empty() || related.iter().any(|s| !s.applied || unsafe_keys.contains(&s.key)) {
            continue;
        }
        // More than the NAS's memory, a quota Nextcloud misreads, or fast
        // queries counted as slow are found, not chosen, until the user says
        // to keep it.
        if (f.id.ends_with("_over_ram") || f.id == "sec.quota_format" || f.id == "db.slow_log_noise") && !related.iter().any(|s| s.kept) {
            continue;
        }
        // A critical problem stays one, whoever chose it.
        if related.iter().any(|s| s.own_choice) && f.severity > ncm_api::Severity::Info && f.severity != ncm_api::Severity::Critical {
            f.severity = ncm_api::Severity::Info;
            f.own_choice = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncm_api::{CacheKind, Finding, Group, Severity};
    use serde_json::json;

    fn observed() -> Observed {
        let mut o = Observed { installed: true, ..Observed::default() };
        o.php_fpm.insert("memory_limit".into(), "256M".into());
        o.php_fpm.insert("date.timezone".into(), "Europe/Amsterdam".into());
        o.system_config.insert("memcache.local".into(), json!("\\OC\\Memcache\\APCu"));
        o.background_mode = Some("cron".into());
        o
    }

    fn facts() -> SystemFacts {
        let mut f = SystemFacts { timezone: "Europe/Amsterdam".into(), ..SystemFacts::default() };
        for z in ["Europe/Amsterdam", "Europe/Berlin"] {
            f.timezone_rules.insert(z.into(), "CET-1CEST,M3.5.0,M10.5.0/3".into());
        }
        f
    }

    fn state<'a>(s: &'a [SettingState], key: &str) -> &'a SettingState {
        s.iter().find(|x| x.key == key).unwrap()
    }

    #[test]
    fn own_choice_applied_is_a_note() {
        let mut target = Profile::default();
        target.php.memory_limit = "256M".into();
        let recommended = Profile::default();
        let s = states(&observed(), &target, &recommended, &facts(), &BTreeMap::new(), &BTreeMap::new());
        let mem = state(&s, "php.memory_limit");
        assert!(mem.applied && mem.own_choice && mem.recommended == "1G");
        let mut findings = vec![Finding {
            id: "perf.php_memory".into(),
            group: Group::Performance,
            severity: Severity::Warning,
            title: String::new(),
            args: BTreeMap::new(),
            current: None,
            wanted: None,
            fixable: true,
            needs_step_up: true,
            own_choice: false,
            settings: Vec::new(),
            guide: None,
            own_service: None,
        }];
        soften(&mut findings, &s, &[]);
        assert_eq!((findings[0].severity, findings[0].own_choice), (Severity::Info, true));
        // Unsafe targets stay warnings.
        findings[0].severity = Severity::Warning;
        findings[0].own_choice = false;
        soften(&mut findings, &s, &["php.memory_limit".into()]);
        assert_eq!(findings[0].severity, Severity::Warning);
    }

    #[test]
    fn a_target_not_applied_counts() {
        let mut target = Profile::default();
        target.php.memory_limit = "2G".into();
        let s = states(&observed(), &target, &Profile::default(), &facts(), &BTreeMap::new(), &BTreeMap::new());
        assert!(!state(&s, "php.memory_limit").applied);
    }

    #[test]
    fn apcu_only_target_has_no_redis_to_apply() {
        let mut target = Profile::default();
        target.cache.kind = CacheKind::ApcuOnly;
        target.php.sessions_in_redis = false;
        let s = states(&observed(), &target, &Profile::default(), &facts(), &BTreeMap::new(), &BTreeMap::new());
        for key in ["cache.kind", "cache.locking", "cache.distributed", "php.sessions_in_redis"] {
            assert!(state(&s, key).applied, "{key}");
        }
        assert!(state(&s, "cache.kind").own_choice);
        // A target with Redis sessions is not applied while PHP keeps files.
        let s = states(&observed(), &Profile::default(), &Profile::default(), &facts(), &BTreeMap::new(), &BTreeMap::new());
        assert!(!state(&s, "php.sessions_in_redis").applied);
    }

    #[test]
    fn berlin_target_matches_amsterdam_on_dsm() {
        let mut target = Profile::default();
        target.php.timezone = "Europe/Berlin".into();
        let s = states(&observed(), &target, &Profile::default(), &facts(), &BTreeMap::new(), &BTreeMap::new());
        let tz = state(&s, "php.timezone");
        assert!(tz.applied && !tz.own_choice, "{tz:?}");
    }

    #[test]
    fn what_the_installation_has_is_no_improvement() {
        // The stored target is behind; the installation has the recommendation.
        let mut target = Profile::default();
        target.php.memory_limit = "512M".into();
        let mut o = observed();
        o.php_fpm.insert("memory_limit".into(), "1024M".into());
        let s = states(&o, &target, &Profile::default(), &facts(), &BTreeMap::new(), &BTreeMap::new());
        let mem = state(&s, "php.memory_limit");
        assert!(mem.in_place && mem.own_choice && !mem.applied, "{mem:?}");
        // A value not set whose default is the recommendation.
        target.kept.nextcloud_unset = vec!["loglevel".into(), "maintenance_window_start".into()];
        let s = states(&o, &target, &Profile::default(), &facts(), &BTreeMap::new(), &BTreeMap::new());
        assert!(!state(&s, "nextcloud.loglevel").own_choice);
        assert!(state(&s, "nextcloud.maintenance_window_start").own_choice);
        // The recommendation knows no value for it.
        target.cache.kind = CacheKind::RedisContainer;
        let mut rec = Profile::default();
        rec.cache.kind = CacheKind::RedisExternal;
        let s = states(&o, &target, &rec, &facts(), &BTreeMap::new(), &BTreeMap::new());
        assert!(!state(&s, "cache.maxmemory").own_choice);
    }

    #[test]
    fn taking_more_php_values_changes_only_those() {
        let mut stored = Profile::default();
        stored.kept.php_ini.insert("opcache.save_comments".into(), "0".into());
        assert_eq!(limit(&["kept.php_ini".into()], &stored).ini, ["opcache.save_comments"]);
    }

    #[test]
    fn changed_recommendations_are_noticed() {
        let target = Profile::default();
        let mut seen = recommendations(&target, &Profile::default(), &facts());
        seen.insert("php.memory_limit".into(), "512M".into());
        let s = states(&observed(), &target, &Profile::default(), &facts(), &seen, &BTreeMap::new());
        assert!(state(&s, "php.memory_limit").recommendation_changed);
        assert!(!state(&s, "php.upload_max_filesize").recommendation_changed);
    }

    #[test]
    fn a_larger_value_on_a_working_system_is_no_reason_to_change() {
        let mut o = observed();
        o.php_fpm.insert("memory_limit".into(), "20G".into());
        o.database = Some(ncm_api::DatabaseInfo {
            variables: [("transaction_isolation".to_string(), "REPEATABLE-READ".to_string())].into_iter().collect(),
            ..ncm_api::DatabaseInfo::default()
        });
        let mut target = Profile::default();
        target.database.kind = DatabaseKind::MariadbContainer;
        target.php.memory_limit = "20G".into();
        target.database.transaction_isolation = "REPEATABLE-READ".into();
        let s = states(&o, &target, &Profile::default(), &facts(), &BTreeMap::new(), &BTreeMap::new());
        let mem = state(&s, "php.memory_limit");
        assert!(mem.applied && mem.own_choice && mem.current_higher, "{mem:?}");
        assert_eq!(mem.importance, Importance::Optional);
        let iso = state(&s, "database.transaction_isolation");
        assert!(iso.own_choice && !iso.current_higher);
        assert_eq!(iso.importance, Importance::Advised);
        assert_eq!(state(&s, "nextcloud.loglevel").importance, Importance::Optional);
    }

    #[test]
    fn a_request_ceiling_above_the_nas_memory_is_advised() {
        let mut o = observed();
        o.php_fpm.insert("memory_limit".into(), "200G".into());
        let mut target = Profile::default();
        target.php.memory_limit = "200G".into();
        let f = SystemFacts { memory_mb: 20480, ..facts() };
        let s = states(&o, &target, &Profile::default(), &f, &BTreeMap::new(), &BTreeMap::new());
        let mem = state(&s, "php.memory_limit");
        assert!(mem.over_ram && !mem.current_higher, "{mem:?}");
        assert_eq!(mem.importance, Importance::Advised);
        // 20G on a NAS with 20 GB is still "more than recommended", not over.
        o.php_fpm.insert("memory_limit".into(), "16G".into());
        target.php.memory_limit = "16G".into();
        let s = states(&o, &target, &Profile::default(), &f, &BTreeMap::new(), &BTreeMap::new());
        let mem = state(&s, "php.memory_limit");
        assert!(!mem.over_ram && mem.current_higher);
    }

    #[test]
    fn a_complete_open_basedir_is_only_tidied() {
        let mut o = observed();
        let recommended = Profile::default();
        let f = facts();
        let full = crate::config::php::open_basedir(&recommended, &f);
        // Everything needed, in another order and without /proc entries.
        let mut parts: Vec<&str> = full.split(':').filter(|x| !x.starts_with("/proc/")).collect();
        parts.reverse();
        o.open_basedir = Some(parts.join(":"));
        let mut target = recommended.clone();
        target.kept.open_basedir = o.open_basedir.clone().unwrap();
        let s = states(&o, &target, &recommended, &f, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(state(&s, "kept.open_basedir").importance, Importance::Optional);
        // The data folder missing: advised.
        let without: Vec<&str> = parts.iter().copied().filter(|x| *x != recommended.paths.data).collect();
        o.open_basedir = Some(without.join(":"));
        target.kept.open_basedir = o.open_basedir.clone().unwrap();
        let s = states(&o, &target, &recommended, &f, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(state(&s, "kept.open_basedir").importance, Importance::Advised);
    }
}
