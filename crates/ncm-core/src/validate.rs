//! Checks of a profile before it is saved or applied.

use std::collections::BTreeMap;

use ncm_api::{CacheKind, DatabaseKind, Profile, RuntimeKind, Severity, SystemFacts, Validation, ValidationIssue, WebServer};

use crate::units::{parse_redis_size, parse_size, valid_quota};

const MB: u64 = 1 << 20;

struct Issues(Vec<ValidationIssue>);

impl Issues {
    fn push(&mut self, field: &str, severity: Severity, message: &str, args: &[(&str, String)]) {
        self.0.push(ValidationIssue {
            field: field.into(),
            severity,
            message: message.into(),
            args: args.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect::<BTreeMap<_, _>>(),
        });
    }
    fn error(&mut self, field: &str, message: &str, args: &[(&str, String)]) {
        self.push(field, Severity::Critical, message, args);
    }
    fn warn(&mut self, field: &str, message: &str, args: &[(&str, String)]) {
        self.push(field, Severity::Warning, message, args);
    }
}

/// Checks a profile. Errors (`Critical`) block saving; warnings explain risks.
pub fn validate(p: &Profile, facts: &SystemFacts) -> Validation {
    let mut i = Issues(Vec::new());
    let ram = facts.memory_mb * MB;

    // Host name
    if !p.hostname.is_empty() && !valid_hostname(&p.hostname) {
        i.error("hostname", "valid-hostname", &[]);
    }
    for (n, d) in p.nextcloud.trusted_domains.iter().enumerate() {
        if !valid_hostname(d.split(':').next().unwrap_or(d)) {
            i.error(&format!("nextcloud.trusted_domains.{n}"), "valid-hostname", &[]);
        }
    }

    // Paths
    for (field, path) in [
        ("paths.webroot", &p.paths.webroot),
        ("paths.data", &p.paths.data),
        ("paths.sockets", &p.paths.sockets),
        ("paths.backups", &p.paths.backups),
        ("paths.project", &p.paths.project),
    ] {
        if !valid_volume_path(path) {
            i.error(field, "valid-volume-path", &[("path", path.clone())]);
        }
    }
    for (field, path) in [("paths.log_file", &p.paths.log_file), ("paths.temp", &p.paths.temp)] {
        if !path.is_empty() && !valid_volume_path(path) {
            i.error(field, "valid-volume-path", &[("path", path.clone())]);
        }
    }
    let data_in_webroot = is_inside(&p.paths.data, &p.paths.webroot);
    if data_in_webroot {
        if p.runtime.web_server == WebServer::Nginx {
            i.error("paths.data", "valid-data-outside-webroot-nginx", &[]);
        } else {
            i.warn("paths.data", "valid-data-outside-webroot", &[]);
        }
    }

    // PHP limits
    let upload = parse_size(&p.php.upload_max_filesize);
    let post = parse_size(&p.php.post_max_size);
    match (upload, post) {
        (Some(u), Some(post)) if post < u => {
            i.error("php.post_max_size", "valid-post-below-upload", &[]);
        }
        (None, _) if !is_unlimited(&p.php.upload_max_filesize) => {
            i.error("php.upload_max_filesize", "valid-size", &[]);
        }
        (_, None) if !is_unlimited(&p.php.post_max_size) => {
            i.error("php.post_max_size", "valid-size", &[]);
        }
        _ => {}
    }
    match parse_size(&p.php.memory_limit) {
        Some(m) if m < 512 * MB => i.warn("php.memory_limit", "valid-memory-below-512", &[]),
        Some(m) if ram > 0 && m > ram / 2 => i.warn("php.memory_limit", "valid-memory-high", &[]),
        None if !is_unlimited(&p.php.memory_limit) => i.error("php.memory_limit", "valid-size", &[]),
        _ => {}
    }
    if parse_size(&p.php.cli_memory_limit).is_some_and(|m| m < 512 * MB) {
        i.warn("php.cli_memory_limit", "valid-memory-below-512", &[]);
    }
    if p.php.output_buffering != "off" && p.php.output_buffering != "Off" {
        i.warn("php.output_buffering", "valid-output-buffering", &[]);
    }
    if !["static", "dynamic", "ondemand"].contains(&p.php.fpm.mode.as_str()) {
        i.error("php.fpm.mode", "valid-fpm-mode", &[]);
    }
    let f = &p.php.fpm;
    if f.max_children == 0
        || f.min_spare_servers > f.start_servers
        || f.start_servers > f.max_spare_servers
        || f.max_spare_servers > f.max_children
    {
        i.error("php.fpm", "valid-fpm-order", &[]);
    }
    if ram > 0 {
        let worker_memory = u64::from(f.max_children) * 64 * MB;
        if worker_memory > ram * 3 / 4 {
            i.warn("php.fpm.max_children", "valid-fpm-memory", &[("workers", f.max_children.to_string())]);
        }
    }
    if p.runtime.kind == RuntimeKind::Native && p.runtime.web_server == WebServer::Apache {
        if !p.web.max_request_workers.is_multiple_of(32) {
            i.warn("web.max_request_workers", "valid-apache-multiple-32", &[]);
        }
        if p.web.max_request_workers < f.max_children {
            i.warn("web.max_request_workers", "valid-apache-below-fpm", &[]);
        }
    }
    for path in &p.php.extra_open_basedir {
        if !crate::config::guard::open_basedir_part(path) {
            i.error("php.extra_open_basedir", "valid-open-basedir-path", &[("path", path.clone())]);
        }
    }
    for ext in ["exif", "gd", "intl", "zip", "curl", "mysqli", "pdo_mysql", "sodium", "bcmath", "gmp"] {
        if !p.php.extensions.iter().any(|e| e == ext) {
            i.warn("php.extensions", "valid-extension-missing", &[("extension", ext.into())]);
        }
    }
    if p.cache.kind != CacheKind::ApcuOnly && !p.php.extensions.iter().any(|e| e == "redis") {
        i.error("php.extensions", "valid-redis-extension", &[]);
    }
    if !p.php.timezone.is_empty() && !valid_timezone(&p.php.timezone) {
        i.error("php.timezone", "valid-timezone", &[]);
    }
    if !p.nextcloud.log_timezone.is_empty() && !valid_timezone(&p.nextcloud.log_timezone) {
        i.error("nextcloud.log_timezone", "valid-timezone", &[]);
    }

    // Database
    let pool = parse_size(&p.database.buffer_pool_size);
    if pool.is_none() {
        i.error("database.buffer_pool_size", "valid-size", &[]);
    }
    if let Some(pool) = pool {
        if pool < 128 * MB {
            i.warn("database.buffer_pool_size", "valid-buffer-pool-small", &[]);
        }
        if ram > 0 && pool > ram / 2 {
            i.warn("database.buffer_pool_size", "valid-buffer-pool-large", &[]);
        }
    }
    if p.database.transaction_isolation != "READ-COMMITTED" {
        i.warn("database.transaction_isolation", "valid-read-committed", &[]);
    }
    if !p.database.character_set.starts_with("utf8mb4") {
        i.error("database.character_set", "valid-utf8mb4", &[]);
    }
    if !valid_identifier(&p.database.name) {
        i.error("database.name", "valid-identifier", &[]);
    }
    if !valid_identifier(&p.database.user) || p.database.user == "root" {
        i.error("database.user", "valid-db-user", &[]);
    }
    if p.database.max_connections < u32::from(f.max_children > 0) * (f.max_children + 10) {
        i.warn("database.max_connections", "valid-db-connections", &[]);
    }
    if p.database.kind == DatabaseKind::Mariadb10Package {
        i.warn("database.kind", "valid-mariadb10-old", &[]);
    }
    if p.database.binlog && p.database.binlog_expire_days == 0 {
        i.warn("database.binlog_expire_days", "valid-binlog-forever", &[]);
    }

    // Cache
    match parse_redis_size(&p.cache.maxmemory) {
        Some(0) => i.warn("cache.maxmemory", "valid-redis-unlimited", &[]),
        Some(_) => {}
        None => i.error("cache.maxmemory", "valid-size", &[]),
    }
    let keeps_state = p.cache.locking || (p.php.sessions_in_redis && p.runtime.kind == RuntimeKind::Native);
    if p.cache.maxmemory_policy != "noeviction" && p.cache.kind != CacheKind::ApcuOnly && keeps_state {
        i.warn("cache.maxmemory_policy", "valid-redis-eviction", &[]);
    }
    if !["noeviction", "allkeys-lru", "volatile-lru", "allkeys-lfu", "volatile-lfu", "allkeys-random", "volatile-random", "volatile-ttl"]
        .contains(&p.cache.maxmemory_policy.as_str())
    {
        i.error("cache.maxmemory_policy", "valid-redis-policy", &[]);
    }
    if p.cache.session_db == 0 && p.php.sessions_in_redis {
        i.warn("cache.session_db", "valid-redis-session-db", &[]);
    }
    if p.php.sessions_in_redis && p.cache.kind == CacheKind::ApcuOnly {
        i.error("php.sessions_in_redis", "valid-sessions-need-redis", &[]);
    }
    if p.cache.dbindex > 15 {
        i.error("cache.dbindex", "valid-redis-db", &[]);
    }
    if p.cache.session_db > 15 {
        i.error("cache.session_db", "valid-redis-db", &[]);
    }
    if p.php.sessions_in_redis && p.cache.session_db == p.cache.dbindex {
        i.error("cache.session_db", "valid-redis-db-shared", &[]);
    }
    let docker = p.runtime.kind == RuntimeKind::Docker;
    match p.cache.kind {
        CacheKind::RedisPackage if docker => i.error("cache.kind", "valid-redis-package-native", &[]),
        CacheKind::RedisExternal => {
            let e = &p.cache.external;
            if e.socket.is_empty() {
                if !valid_redis_host(&e.host) || e.port == 0 {
                    i.error("cache.external.host", "valid-redis-host", &[]);
                }
            } else if !crate::config::guard::redis_socket_allowed(&e.socket) {
                i.error("cache.external.socket", "valid-redis-socket", &[]);
            }
        }
        _ => {}
    }
    if p.cache.kind != CacheKind::ApcuOnly
        && !p.cache.local_in_redis
        && !p.cache.distributed
        && !p.cache.locking
        && !p.php.sessions_in_redis
    {
        i.warn("cache.kind", "valid-redis-unused", &[]);
    }
    if !p.cache.project.is_empty()
        && (!valid_volume_path(&p.cache.project) || p.cache.project.contains("/@") || p.cache.project.split('/').count() < 4)
    {
        i.error("cache.project", "valid-path", &[]);
    }

    // Nextcloud
    if !["cron", "ajax", "webcron"].contains(&p.nextcloud.background_mode.as_str()) {
        i.error("nextcloud.background_mode", "valid-background-mode", &[]);
    } else if p.nextcloud.background_mode != "cron" {
        i.warn("nextcloud.background_mode", "valid-background-not-cron", &[]);
    }
    if !p.nextcloud.cache_path.is_empty() && !valid_volume_path(&p.nextcloud.cache_path) {
        i.error("nextcloud.cache_path", "valid-path", &[]);
    }
    if !p.nextcloud.overwrite_cli_url.is_empty() && !valid_base_url(&p.nextcloud.overwrite_cli_url) {
        i.error("nextcloud.overwrite_cli_url", "valid-url", &[]);
    }
    for d in &p.nextcloud.trusted_domains {
        let host = d.rsplit_once(':').filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit())).map_or(d.as_str(), |(h, _)| h);
        if !valid_hostname(host.trim_start_matches("*.")) {
            i.error("nextcloud.trusted_domains", "valid-hostname", &[("value", d.clone())]);
        }
    }
    if p.nextcloud.maintenance_window_start > 23 {
        i.error("nextcloud.maintenance_window_start", "valid-hour", &[]);
    }
    if p.nextcloud.loglevel > 4 {
        i.error("nextcloud.loglevel", "valid-loglevel", &[]);
    } else if p.nextcloud.loglevel < 2 {
        i.warn("nextcloud.loglevel", "valid-loglevel-verbose", &[]);
    }
    if !p.nextcloud.default_phone_region.is_empty()
        && !(p.nextcloud.default_phone_region.len() == 2 && p.nextcloud.default_phone_region.chars().all(|c| c.is_ascii_uppercase()))
    {
        i.error("nextcloud.default_phone_region", "valid-phone-region", &[]);
    }
    if !valid_quota(&p.nextcloud.sharing.default_quota) {
        i.error("nextcloud.sharing.default_quota", "valid-quota", &[]);
    }
    for proxy in &p.nextcloud.trusted_proxies {
        if proxy == "0.0.0.0/0" || proxy == "::/0" || proxy.ends_with("/8") || proxy.ends_with("/16") {
            i.warn("nextcloud.trusted_proxies", "valid-proxies-wide", &[("proxy", proxy.clone())]);
        }
    }
    if let Some(mail) = &p.nextcloud.mail {
        if !mail.host.is_empty() && !valid_hostname(&mail.host) {
            i.error("nextcloud.mail.host", "valid-hostname", &[]);
        }
        if !["", "ssl", "tls"].contains(&mail.secure.as_str()) {
            i.error("nextcloud.mail.secure", "valid-mail-secure", &[]);
        }
    }

    // Web
    if p.web.timeout_seconds < 60 {
        i.warn("web.timeout_seconds", "valid-timeout-short", &[]);
    }

    // Kernel: only known keys
    for key in p.kernel.values.keys() {
        if !crate::config::sysctl::ALLOWED.contains(&key.as_str()) {
            i.error("kernel.values", "valid-sysctl-key", &[("key", key.clone())]);
        }
    }
    for (key, value) in &p.kernel.values {
        if value.is_empty() || !value.chars().all(|c| c.is_ascii_digit() || c == ' ') {
            i.error("kernel.values", "valid-sysctl-value", &[("key", key.clone())]);
        }
    }

    // Cron
    if !(1..=60).contains(&p.cron.interval_minutes) {
        i.error("cron.interval_minutes", "valid-cron-interval", &[]);
    } else if p.cron.interval_minutes != 5 {
        i.warn("cron.interval_minutes", "valid-cron-five", &[]);
    }

    // Expert
    // Only settings the root helper will write (see `config::guard`).
    for (key, value) in &p.expert.php_ini {
        if !valid_ini_key(key) {
            i.error("expert.php_ini", "valid-ini-key", &[("key", key.clone())]);
        } else if ["open_basedir", "disable_functions", "extension", "zend_extension"].contains(&key.as_str()) {
            i.error("expert.php_ini", "valid-ini-reserved", &[("key", key.clone())]);
        } else if !crate::config::guard::php_key_allowed(key) {
            i.error("expert.php_ini", "valid-ini-not-allowed", &[("key", key.clone())]);
        } else if value.contains(['\n', '\r', '"']) || crate::config::guard::php_setting(key, value).is_err() {
            i.error("expert.php_ini", "valid-ini-value", &[("key", key.clone())]);
        }
    }
    for key in p.expert.system_config.keys() {
        if !valid_ini_key(key) || crate::secrets::is_secret_key(key) {
            i.error("expert.system_config", "valid-config-key", &[("key", key.clone())]);
        }
    }

    let ok = !i.0.iter().any(|x| x.severity == Severity::Critical);
    Validation { ok, issues: i.0 }
}

fn is_unlimited(text: &str) -> bool {
    matches!(text.trim(), "-1" | "0")
}

/// A DNS name or an IP address.
/// `https://host[:port][/path]` (or http) without spaces, quotes or a query.
pub fn valid_base_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else { return false };
    let (hostport, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host =
        hostport.rsplit_once(':').filter(|(_, p)| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())).map_or(hostport, |(h, _)| h);
    valid_hostname(host) && path.chars().all(|c| c.is_ascii_alphanumeric() || "-._~/".contains(c)) && url.len() <= 200
}

/// A Redis host Nextcloud may connect to: a host name or address, but never
/// DSM's own Redis services (they have no TCP port; this only keeps
/// loopback ports of other system services out).
pub fn valid_redis_host(host: &str) -> bool {
    valid_hostname(host) && host != "0.0.0.0" && host != "::"
}

pub fn valid_hostname(name: &str) -> bool {
    if name.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    !name.is_empty()
        && name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

/// An absolute path on a data volume without tricks.
pub fn valid_volume_path(path: &str) -> bool {
    let re = regex::Regex::new(r"^/volume[0-9]+(/[A-Za-z0-9._@+ -][A-Za-z0-9._@+ -]*)+$").expect("static regex");
    re.is_match(path) && !path.split('/').any(|part| part == ".." || part == ".") && !path.contains("//") && !path.ends_with('/')
}

/// A volume path the root helper may create folders in: like
/// [`valid_volume_path`], but no component may start with `@` (DSM's system
/// folders such as `@appstore`, `@docker`) or `#` (`#recycle`, `#snapshot`).
pub fn valid_managed_path(path: &str) -> bool {
    valid_volume_path(path) && path.split('/').skip(2).all(|part| !part.starts_with(['@', '#']) && part != "." && part != "..")
}

/// `inner` is `outer` or below it.
pub fn is_inside(inner: &str, outer: &str) -> bool {
    let outer = outer.trim_end_matches('/');
    inner == outer || inner.starts_with(&format!("{outer}/"))
}

fn valid_identifier(name: &str) -> bool {
    !name.is_empty() && name.len() <= 32 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn valid_ini_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// `Region/City` from the tz database; checked by form, not by list.
pub fn valid_timezone(tz: &str) -> bool {
    tz == "UTC"
        || (tz.contains('/')
            && tz.len() <= 64
            && tz.split('/').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "_+-".contains(c))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;
    use ncm_api::TemplateId;

    fn facts() -> SystemFacts {
        SystemFacts { memory_mb: 8192, cpu_cores: 4, timezone: "Europe/Berlin".into(), ..SystemFacts::default() }
    }

    #[test]
    fn templates_are_valid() {
        for id in [TemplateId::Recommended, TemplateId::Lean, TemplateId::ManyUsers] {
            let mut p = templates::build(id, &facts());
            p.hostname = "cloud.example.com".into();
            let v = validate(&p, &facts());
            assert!(v.ok, "{id:?}: {:?}", v.issues);
        }
    }

    #[test]
    fn post_below_upload_is_an_error() {
        let mut p = templates::build(TemplateId::Recommended, &facts());
        p.php.upload_max_filesize = "10G".into();
        p.php.post_max_size = "1G".into();
        let v = validate(&p, &facts());
        assert!(!v.ok);
        assert!(v.issues.iter().any(|i| i.message == "valid-post-below-upload"));
    }

    #[test]
    fn nginx_needs_data_outside_the_webroot() {
        let mut p = templates::build(TemplateId::Recommended, &facts());
        p.runtime.web_server = WebServer::Nginx;
        p.paths.data = format!("{}/data", p.paths.webroot);
        assert!(!validate(&p, &facts()).ok);
    }

    #[test]
    fn decimal_comma_quota_is_refused() {
        let mut p = templates::build(TemplateId::Recommended, &facts());
        p.nextcloud.sharing.default_quota = "200,3 MB".into();
        assert!(validate(&p, &facts()).issues.iter().any(|i| i.message == "valid-quota"));
    }

    #[test]
    fn paths_must_be_plain() {
        assert!(valid_volume_path("/volume1/web/nextcloud"));
        assert!(valid_volume_path("/volume1/@nc data"));
        assert!(!valid_volume_path("/volume1/web/../etc"));
        assert!(!valid_volume_path("/etc/passwd"));
        assert!(!valid_volume_path("/volume1/web/"));
        assert!(!valid_volume_path("/volume1/a:b"));
        assert!(!valid_volume_path("/volume1/a\nb"));
    }

    #[test]
    fn managed_paths_avoid_system_folders() {
        assert!(valid_managed_path("/volume1/docker/nextcloud"));
        assert!(valid_managed_path("/volume1/nc-data"));
        assert!(valid_managed_path("/volume1/web/nc@home"));
        assert!(!valid_managed_path("/volume1/@appstore/SomePackage"));
        assert!(!valid_managed_path("/volume1/@docker"));
        assert!(!valid_managed_path("/volume1/docker/@eaDir"));
        assert!(!valid_managed_path("/volume1/#recycle/x"));
        assert!(!valid_managed_path("/volume1/docker/../@appstore"));
        assert!(!valid_managed_path("/volume1/docker/./x"));
        assert!(!valid_managed_path("/etc/x"));
    }

    #[test]
    fn hostnames() {
        assert!(valid_hostname("cloud.example.com"));
        assert!(valid_hostname("192.0.2.10"));
        assert!(!valid_hostname("bad host"));
        assert!(!valid_hostname("-x.example"));
    }

    #[test]
    fn unknown_sysctl_keys_are_refused() {
        let mut p = templates::build(TemplateId::Recommended, &facts());
        p.kernel.values.insert("kernel.core_pattern".into(), "|/tmp/x".into());
        assert!(!validate(&p, &facts()).ok);
    }

    #[test]
    fn reserved_ini_keys_are_refused() {
        let mut p = templates::build(TemplateId::Recommended, &facts());
        p.expert.php_ini.insert("open_basedir".into(), "/".into());
        assert!(!validate(&p, &facts()).ok);
    }

    #[test]
    fn only_safe_ini_settings() {
        let mut p = templates::build(TemplateId::Recommended, &facts());
        p.expert.php_ini.insert("max_input_vars".into(), "2000".into());
        assert!(validate(&p, &facts()).ok);
        for (k, v) in [
            ("auto_prepend_file", "data://text/plain;base64,PD9waHA="),
            ("allow_url_include", "1"),
            ("include_path", "/tmp"),
            ("opcache.preload", "/tmp/x.php"),
            ("sendmail_path", "/tmp/x"),
            ("memory_limit", "1G;x"),
        ] {
            let mut bad = p.clone();
            bad.expert.php_ini.insert(k.into(), v.into());
            assert!(!validate(&bad, &facts()).ok, "{k}");
        }
        let mut bad = p;
        bad.php.extra_open_basedir.push("/etc".into());
        assert!(!validate(&bad, &facts()).ok);
    }
}
