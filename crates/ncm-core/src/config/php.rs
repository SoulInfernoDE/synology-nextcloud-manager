//! PHP: the Web Station profile (FPM) and the ini file of the command line.
//!
//! Web Station writes the profile's `user_settings.ini` again at every start,
//! so the profile is only changed through its API. The command line (`occ`,
//! `cron.php`) reads its own ini files; the manager keeps one file of its own
//! there, which PHP package updates leave alone.

use std::collections::BTreeMap;

use ncm_api::{CacheKind, DatabaseKind, Profile, SystemFacts};
use serde_json::json;

use super::secret;

/// File name of the manager's CLI ini, loaded last.
pub const CLI_INI_NAME: &str = "zz-nextcloud-manager.ini";

/// The CLI ini folder of a PHP package, e.g. `/usr/local/etc/php84/cli/conf.d`.
pub fn cli_ini_dir(php_version: &str) -> String {
    format!("/usr/local/etc/php{}/cli/conf.d", php_version.replace('.', ""))
}

/// The PHP binary of a version, e.g. `/usr/local/bin/php84`.
pub fn php_binary(php_version: &str) -> String {
    format!("/usr/local/bin/php{}", php_version.replace('.', ""))
}

/// Paths of the socket files.
pub fn mysql_socket(p: &Profile) -> String {
    // The socket an adopted installation names in `dbhost`.
    if let Some((_, path)) = p.database.host.split_once(":/") {
        return format!("/{path}");
    }
    match p.database.kind {
        DatabaseKind::Mariadb10Package => "/run/mysqld/mysqld10.sock".into(),
        _ => format!("{}/mysqld/mysqld.sock", p.paths.sockets),
    }
}

/// PHP settings the settings page changes; every other value of a Web
/// Station profile is kept when only these change.
pub const SETTINGS_PAGE_KEYS: &[&str] = &[
    "memory_limit",
    "upload_max_filesize",
    "post_max_size",
    "max_execution_time",
    "max_input_time",
    "date.timezone",
    "opcache.memory_consumption",
    "opcache.interned_strings_buffer",
    "session.save_handler",
    "session.save_path",
    "redis.session.locking_enabled",
    "redis.session.lock_retries",
    "redis.session.lock_wait_time",
];

/// The Redis socket PHP uses, if Redis is reached through one.
pub fn redis_socket(p: &Profile) -> Option<String> {
    super::redis::target(p).filter(super::redis::Target::is_socket).map(|t| t.host)
}

fn dir_of(path: &str) -> Option<String> {
    let (dir, _) = path.rsplit_once('/')?;
    (!dir.is_empty()).then(|| dir.to_string())
}

/// `open_basedir` built from single paths: every folder PHP needs and
/// nothing more. Synology's default hard-codes `/sys/class/net/eth0`; the
/// real interfaces are used here.
pub fn open_basedir(p: &Profile, facts: &SystemFacts) -> String {
    let mut parts: Vec<String> = vec![p.paths.webroot.clone(), p.paths.data.clone()];
    if !p.paths.temp.is_empty() {
        parts.push(p.paths.temp.clone());
    }
    if let Some(dir) = dir_of(&p.paths.log_file) {
        parts.push(dir);
    }
    if p.database.socket
        && let Some(dir) = dir_of(&mysql_socket(p))
    {
        parts.push(dir);
    }
    if super::redis::in_use(p)
        && let Some(dir) = redis_socket(p).as_deref().and_then(dir_of)
    {
        parts.push(dir);
    }
    parts.extend(
        ["/tmp", "/var/services/tmp", "/dev/urandom", "/proc/meminfo", "/proc/cpuinfo", "/proc/uptime"].iter().map(|s| (*s).to_string()),
    );
    let interfaces: Vec<&String> = if facts.interfaces.is_empty() { Vec::new() } else { facts.interfaces.iter().collect() };
    if interfaces.is_empty() {
        parts.push("/sys/class/net/eth0".into());
    }
    for interface in interfaces {
        parts.push(format!("/sys/class/net/{interface}"));
    }
    parts.extend(p.php.extra_open_basedir.iter().cloned());
    let mut seen = Vec::new();
    for part in parts {
        let part = part.trim_end_matches('/').to_string();
        if !part.is_empty() && !part.contains(':') && !seen.contains(&part) {
            seen.push(part);
        }
    }
    seen.join(":")
}

/// Splits `open_basedir` and finds parts that look glued together, like
/// `/tmp/var/services/web` (a missing colon).
pub fn suspicious_open_basedir(value: &str) -> Vec<String> {
    let known_roots = ["/var/services/", "/volume", "/proc/", "/dev/", "/sys/", "/usr/"];
    value
        .split(':')
        .filter(|part| {
            known_roots.iter().any(|root| part.find(root).is_some_and(|pos| pos > 0 && !part[..pos].ends_with("/volume")))
                || part.starts_with("/tmp/var/")
        })
        .map(str::to_string)
        .collect()
}

/// The ini values of the FPM profile.
pub fn fpm_settings(p: &Profile) -> BTreeMap<String, String> {
    let mut m = common_settings(p);
    m.insert("memory_limit".into(), p.php.memory_limit.clone());
    m.insert("upload_max_filesize".into(), p.php.upload_max_filesize.clone());
    m.insert("post_max_size".into(), p.php.post_max_size.clone());
    m.insert("max_execution_time".into(), p.php.max_execution_time.to_string());
    m.insert("max_input_time".into(), p.php.max_input_time.to_string());
    m.insert("output_buffering".into(), p.php.output_buffering.clone());
    m.insert("opcache.memory_consumption".into(), p.php.opcache_memory_mb.to_string());
    m.insert("opcache.interned_strings_buffer".into(), p.php.opcache_interned_strings_mb.to_string());
    m.insert("opcache.max_accelerated_files".into(), "20000".into());
    m.insert("opcache.revalidate_freq".into(), "60".into());
    m.insert("opcache.save_comments".into(), "1".into());
    m.insert("apc.shm_size".into(), p.php.apcu_shm_size.clone());
    if super::redis::sessions(p) {
        m.insert("session.save_handler".into(), "redis".into());
        m.insert("session.save_path".into(), redis_session_path(p));
        m.insert("redis.session.locking_enabled".into(), "1".into());
        // Waits at most 2000 × 10 ms for a session lock; -1 (endless) hangs a
        // worker forever when Redis refuses the connection.
        m.insert("redis.session.lock_retries".into(), "2000".into());
        m.insert("redis.session.lock_wait_time".into(), "10000".into());
    }
    for (k, v) in &p.expert.php_ini {
        m.insert(k.clone(), v.clone());
    }
    // An adopted installation keeps the values it had; empty = not set.
    for (k, v) in &p.kept.php_ini {
        if v.is_empty() {
            m.remove(k);
        } else {
            m.insert(k.clone(), v.clone());
        }
    }
    m
}

/// PHP-FPM values that have a field of their own in the profile; all others
/// an adoption keeps in `kept.php_ini`.
pub const FIELD_KEYS: &[&str] = &[
    "memory_limit",
    "upload_max_filesize",
    "post_max_size",
    "max_execution_time",
    "max_input_time",
    "output_buffering",
    "opcache.memory_consumption",
    "opcache.interned_strings_buffer",
    "apc.shm_size",
    "date.timezone",
    "default_socket_timeout",
    "session.save_handler",
    "session.save_path",
];

/// The `open_basedir` the profile wants: the one an adoption kept, or the
/// one the manager composes.
pub fn effective_open_basedir(p: &Profile, facts: &SystemFacts) -> String {
    if p.kept.open_basedir.is_empty() { open_basedir(p, facts) } else { p.kept.open_basedir.clone() }
}

/// Values both FPM and CLI need.
fn common_settings(p: &Profile) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("default_socket_timeout".into(), p.php.default_socket_timeout.to_string());
    if !p.php.timezone.is_empty() {
        m.insert("date.timezone".into(), p.php.timezone.clone());
    }
    if p.database.socket && matches!(p.database.kind, DatabaseKind::MariadbContainer | DatabaseKind::Mariadb10Package) {
        let socket = mysql_socket(p);
        m.insert("mysqli.default_socket".into(), socket.clone());
        m.insert("pdo_mysql.default_socket".into(), socket);
    }
    m
}

/// A Redis `session.save_path` as it works: the address and the parameters
/// as a set; order does not matter, and `weight=1` (phpredis' default, only
/// used to spread sessions over several servers) is the same as none.
fn session_path_meaning(v: &str) -> (String, BTreeMap<String, String>) {
    let v = v.trim().trim_matches('"');
    let (base, query) = v.split_once('?').unwrap_or((v, ""));
    let params = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .filter(|(k, v)| !(*k == "weight" && *v == "1"))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    (base.to_string(), params)
}

/// Whether two `session.save_path` values mean the same.
pub fn same_session_path(a: &str, b: &str) -> bool {
    session_path_meaning(a) == session_path_meaning(b)
}

/// In a Web Station profile about to be written, the current
/// `session.save_path` stays as it is written when it means the same.
pub fn keep_session_path(new: &mut serde_json::Value, current: Option<&serde_json::Value>) {
    let key = "session.save_path";
    let Some(cur) = current.and_then(|c| c.get("php_settings")).and_then(|s| s.get(key)).and_then(serde_json::Value::as_str) else {
        return;
    };
    let Some(settings) = new.get_mut("php_settings").and_then(serde_json::Value::as_object_mut) else { return };
    if settings.get(key).and_then(serde_json::Value::as_str).is_some_and(|n| same_session_path(n, cur)) {
        let kept = quoted([(key.to_string(), cur.trim_matches('"').to_string())].into_iter().collect());
        settings.insert(key.into(), serde_json::Value::String(kept[key].clone()));
    }
}

/// `session.save_path` for Redis: socket or host, the session database and
/// the password placeholder (filled in by the helper).
pub fn redis_session_path(p: &Profile) -> String {
    let Some(t) = super::redis::target(p) else { return String::new() };
    let auth = t.secret.map(|name| format!("&auth={}", secret(name))).unwrap_or_default();
    if t.is_socket() {
        format!("unix://{}?persistent=1&database={}{auth}", t.host, p.cache.session_db)
    } else {
        format!("tcp://{}:{}?persistent=1&database={}{auth}", t.host, t.port, p.cache.session_db)
    }
}

/// Settings of the command line: `occ` and `cron.php` need APCu and Redis
/// and more memory than Synology's 128M. There is one such file per PHP
/// version for all installations on it, so it holds nothing that belongs to
/// one installation (the database socket is part of `dbhost` instead).
pub fn cli_ini(p: &Profile) -> String {
    let mut m = common_settings(p);
    m.remove("mysqli.default_socket");
    m.remove("pdo_mysql.default_socket");
    m.insert("memory_limit".into(), p.php.cli_memory_limit.clone());
    m.insert("apc.enable_cli".into(), if p.php.apcu_enable_cli { "1" } else { "0" }.into());
    m.insert("apc.shm_size".into(), p.php.apcu_shm_size.clone());
    m.insert("opcache.enable_cli".into(), if p.php.opcache_enable_cli { "1" } else { "0" }.into());
    for (k, v) in &p.expert.php_ini {
        m.insert(k.clone(), v.clone());
    }
    let mut out = String::from(
        "; Written by Manager for Nextcloud. Settings for occ and cron.php.\n; Changes here are overwritten; use the app instead.\n",
    );
    out.push_str("extension = apcu.so\n");
    out.push_str("extension = redis.so\n");
    for (k, v) in m {
        out.push_str(&format!("{k} = {}\n", ini_value(&v)));
    }
    out
}

fn ini_value(v: &str) -> String {
    if v.chars().all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c)) { v.to_string() } else { format!("\"{v}\"") }
}

/// Parameters for `SYNO.WebStation.PHP.Profile` `add` (or `update` with
/// `uuid`). Extensions not in the package's `extension_list.json` (like
/// `redis` after a PHP package update) are accepted by the API.
pub fn web_station_profile(p: &Profile, facts: &SystemFacts, uuid: Option<&str>, backend: u32) -> serde_json::Value {
    let mut value = json!({
        "profile_name": p.runtime.php_profile,
        "profile_desc": "Managed by Manager for Nextcloud",
        "backend": backend,
        "enable_cache": true,
        "enable_xdebug": false,
        "display_errors": false,
        "custom_open_basedir": true,
        "open_basedir": effective_open_basedir(p, facts),
        "fpm_settings": {
            "mode": p.php.fpm.mode,
            "max_children": p.php.fpm.max_children,
            "start_servers": p.php.fpm.start_servers,
            "min_spare_servers": p.php.fpm.min_spare_servers,
            "max_spare_servers": p.php.fpm.max_spare_servers,
        },
        "extensions": extensions_for_profile(p),
        "php_settings": quoted(fpm_settings(p)),
    });
    if let Some(uuid) = uuid {
        value["uuid"] = json!(uuid);
    }
    value
}

/// Web Station writes the values into an ini file without quotes; PHP's
/// ini parser treats `&`, `;`, `=` and others as syntax there (a Redis
/// `session.save_path` would lose everything after the first `&`). Such
/// values get quotes.
pub fn quoted(m: BTreeMap<String, String>) -> BTreeMap<String, String> {
    m.into_iter()
        .map(|(k, v)| {
            let plain = v.chars().all(|c| c.is_ascii_alphanumeric() || "._-/:,".contains(c));
            let value = if plain || v.starts_with('"') { v } else { format!("\"{}\"", v.replace('"', "")) };
            (k, value)
        })
        .collect()
}

/// Extensions a Web Station PHP profile can switch on: the packages'
/// `extension_list.json` (PHP 8.2 to 8.4) plus `redis`, which the API takes
/// as well. Modules built into PHP (`core`, `cgi-fcgi`, `standard` …) are
/// not among them.
pub const PROFILE_EXTENSIONS: &[&str] = &[
    "bcmath",
    "bz2",
    "calendar",
    "curl",
    "dba",
    "exif",
    "ftp",
    "gd",
    "gettext",
    "gmp",
    "iconv",
    "imagick",
    "imap",
    "intl",
    "ldap",
    "mailparse",
    "memcached",
    "mysqli",
    "openssl",
    "pdo_dblib",
    "pdo_mysql",
    "pdo_pgsql",
    "pdo_sqlite",
    "pgsql",
    "phar",
    "posix",
    "redis",
    "shmop",
    "smbclient",
    "soap",
    "sockets",
    "sodium",
    "sqlite3",
    "ssh2",
    "sysvmsg",
    "sysvsem",
    "sysvshm",
    "xsl",
    "zip",
    "zlib",
];

/// Whether a loaded extension belongs into a Web Station profile.
pub fn profile_extension(name: &str) -> bool {
    PROFILE_EXTENSIONS.contains(&name)
}

/// Web Station lists APCu under the PHP settings, not as an extension.
fn extensions_for_profile(p: &Profile) -> Vec<String> {
    let mut list: Vec<String> = p.php.extensions.iter().filter(|e| profile_extension(e)).cloned().collect();
    if p.cache.kind != CacheKind::ApcuOnly && !list.iter().any(|e| e == "redis") {
        list.push("redis".into());
    }
    list.sort();
    list.dedup();
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;
    use ncm_api::TemplateId;

    fn facts() -> SystemFacts {
        SystemFacts { memory_mb: 8192, interfaces: vec!["ovs_eth0".into()], ..SystemFacts::default() }
    }

    #[test]
    fn session_paths_mean_the_same_in_any_order() {
        let mine = "unix:///v/sockets/redis/redis.sock?auth=@@NCM_SECRET:redis_external_password@@&persistent=1&weight=1&database=10";
        let manager = "\"unix:///v/sockets/redis/redis.sock?persistent=1&database=10&auth=@@NCM_SECRET:redis_external_password@@\"";
        assert!(same_session_path(mine, manager));
        assert!(!same_session_path(mine, &manager.replace("database=10", "database=11")));
        assert!(!same_session_path(&mine.replace("weight=1", "weight=2"), manager));
        let mut new = serde_json::json!({ "php_settings": { "session.save_path": manager } });
        let current = serde_json::json!({ "php_settings": { "session.save_path": mine } });
        keep_session_path(&mut new, Some(&current));
        assert_eq!(new["php_settings"]["session.save_path"], format!("\"{mine}\""));
    }

    #[test]
    fn cli_ini_is_the_same_for_every_installation() {
        let mut a = templates::build(TemplateId::Recommended, &facts());
        let mut b = a.clone();
        a.paths.sockets = "/volume1/docker/one/sockets".into();
        b.paths.sockets = "/volume1/docker/two/sockets".into();
        b.cache.kind = CacheKind::ApcuOnly;
        assert_eq!(cli_ini(&a), cli_ini(&b));
        assert!(!cli_ini(&a).contains(".default_socket"));
    }

    #[test]
    fn open_basedir_from_parts() {
        let p = templates::build(TemplateId::Recommended, &facts());
        let ob = open_basedir(&p, &facts());
        let parts: Vec<&str> = ob.split(':').collect();
        assert!(parts.contains(&"/volume1/web/nextcloud"));
        assert!(parts.contains(&"/volume1/nextcloud-data"));
        assert!(parts.contains(&"/sys/class/net/ovs_eth0"));
        assert!(!parts.contains(&"/sys/class/net/eth0"));
        assert!(parts.contains(&"/volume1/docker/nextcloud-db/sockets/mysqld"));
        assert!(parts.contains(&"/tmp"));
        assert!(suspicious_open_basedir(&ob).is_empty(), "{ob}");
    }

    #[test]
    fn finds_a_missing_colon() {
        let bad = "/proc/meminfo:/dev/urandom:/tmp/var/services/web:/volume1/web";
        assert_eq!(suspicious_open_basedir(bad), vec!["/tmp/var/services/web"]);
        assert!(suspicious_open_basedir("/volume1/web:/volume1/data").is_empty());
    }

    #[test]
    fn sessions_go_to_redis_with_a_placeholder() {
        let p = templates::build(TemplateId::Recommended, &facts());
        let m = fpm_settings(&p);
        assert_eq!(m["session.save_handler"], "redis");
        assert!(m["session.save_path"].contains("@@NCM_SECRET:redis_password@@"));
        assert!(m["session.save_path"].contains("database=10"));
        assert_eq!(m["output_buffering"], "off");
    }

    #[test]
    fn cli_loads_apcu_and_redis() {
        let p = templates::build(TemplateId::Recommended, &facts());
        let ini = cli_ini(&p);
        assert!(ini.contains("extension = apcu.so"));
        assert!(ini.contains("extension = redis.so"));
        assert!(ini.contains("apc.enable_cli = 1"));
        assert!(ini.contains("memory_limit = 1G"));
        assert_eq!(cli_ini_dir("8.4"), "/usr/local/etc/php84/cli/conf.d");
    }

    #[test]
    fn profile_parameters() {
        let p = templates::build(TemplateId::Recommended, &facts());
        let v = web_station_profile(&p, &facts(), Some("u-1"), 13);
        assert_eq!(v["uuid"], "u-1");
        let path = v["php_settings"]["session.save_path"].as_str().unwrap();
        assert!(path.starts_with('"') && path.ends_with('"') && path.contains("&auth="), "{path}");
        assert_eq!(v["php_settings"]["memory_limit"], "1G");
        assert_eq!(v["custom_open_basedir"], true);
        let ext: Vec<String> = serde_json::from_value(v["extensions"].clone()).unwrap();
        assert!(ext.contains(&"redis".to_string()));
        assert!(!ext.contains(&"apcu".to_string()));
    }
}
