//! Adopting an existing installation: what the system has becomes the
//! profile. Nothing changes on the system; the user's own adjustments
//! become the wanted state, and later checks compare against them.

use ncm_api::{CacheKind, DatabaseKind, InstanceKind, Observed, Profile, RuntimeKind, SystemFacts, TemplateId, WebServer};

use crate::templates;

/// A profile that describes the installation as it is.
pub fn profile_from(o: &Observed, kind: InstanceKind, facts: &SystemFacts) -> Profile {
    let mut p = templates::build(templates::suggested(facts), facts);
    p.template = TemplateId::Custom;
    let sys = |key: &str| o.system_config.get(key).and_then(|v| v.as_str().map(str::to_string));
    let sys_num = |key: &str| o.system_config.get(key).and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));

    p.runtime.kind = if kind == InstanceKind::Native { RuntimeKind::Native } else { RuntimeKind::Docker };
    if let Some(v) = &o.php_version
        && let Some((major, minor)) = crate::versions::major_minor(v)
    {
        p.runtime.php_version = format!("{major}.{minor}");
    }
    if let Some(ws) = &o.web_service {
        p.runtime.web_server = if ws.backend.contains("nginx") { WebServer::Nginx } else { WebServer::Apache };
        p.web.timeout_seconds = ws.read_timeout.max(ws.connect_timeout);
        if let Some(name) = &ws.php_profile {
            p.runtime.php_profile = name.clone();
        }
    }
    if let Some(portal) = &o.portal {
        p.hostname = portal.fqdn.clone();
        p.web.hsts = portal.hsts;
    }
    if p.hostname.is_empty()
        && let Some(url) = sys("overwrite.cli.url")
    {
        let host = url.split("://").nth(1).unwrap_or(&url).split(['/', ':']).next().unwrap_or("").to_string();
        if host != "localhost" {
            p.hostname = host;
        }
    }
    p.nextcloud.trusted_domains = o
        .system_config
        .get("trusted_domains")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    if let Some(list) = o.system_config.get("trusted_proxies").and_then(|v| v.as_array()) {
        p.nextcloud.trusted_proxies = list.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
    }
    p.nextcloud.overwrite_protocol = sys("overwriteprotocol").unwrap_or_default();
    p.nextcloud.default_phone_region = sys("default_phone_region").unwrap_or_default();
    p.nextcloud.default_language = sys("default_language").or_else(|| sys("force_language")).unwrap_or_default();
    p.nextcloud.default_locale = sys("default_locale").unwrap_or_default();
    if let Some(h) = sys_num("maintenance_window_start") {
        p.nextcloud.maintenance_window_start = u32::try_from(h).unwrap_or(1);
    }
    if let Some(l) = sys_num("loglevel") {
        p.nextcloud.loglevel = u32::try_from(l).unwrap_or(2);
    }
    if let Some(s) = sys_num("log_rotate_size") {
        p.nextcloud.log_rotate_size = s;
    }

    p.paths.webroot = o.webroot.clone();
    if let Some(d) = &o.datadirectory {
        p.paths.data = d.clone();
    }
    p.paths.log_file = sys("logfile").unwrap_or_default();
    p.paths.temp = sys("tempdirectory").unwrap_or_default();

    // PHP of the web server
    let fpm = |key: &str| o.php_fpm.get(key).cloned();
    if let Some(v) = fpm("memory_limit") {
        p.php.memory_limit = v;
    }
    if let Some(v) = fpm("upload_max_filesize") {
        p.php.upload_max_filesize = v;
    }
    if let Some(v) = fpm("post_max_size") {
        p.php.post_max_size = v;
    }
    if let Some(v) = fpm("max_execution_time").and_then(|v| v.parse().ok()) {
        p.php.max_execution_time = v;
    }
    if let Some(v) = fpm("max_input_time").and_then(|v| v.parse().ok()) {
        p.php.max_input_time = v;
    }
    if let Some(v) = fpm("output_buffering") {
        p.php.output_buffering = v;
    }
    if let Some(v) = fpm("opcache.memory_consumption").and_then(|v| v.parse().ok()) {
        p.php.opcache_memory_mb = v;
    }
    if let Some(v) = fpm("opcache.interned_strings_buffer").and_then(|v| v.parse().ok()) {
        p.php.opcache_interned_strings_mb = v;
    }
    if let Some(v) = fpm("apc.shm_size") {
        p.php.apcu_shm_size = v;
    }
    if let Some(v) = fpm("date.timezone") {
        p.php.timezone = v;
    }
    p.php.sessions_in_redis = fpm("session.save_handler").is_some_and(|h| h == "redis");
    if let Some(f) = &o.fpm {
        p.php.fpm = f.clone();
    }
    if !o.php_extensions_fpm.is_empty() {
        p.php.extensions =
            o.php_extensions_fpm.iter().filter(|e| *e == "apcu" || crate::config::php::profile_extension(e)).cloned().collect();
    }
    if let Some(v) = o.php_cli.get("memory_limit") {
        p.php.cli_memory_limit = v.clone();
    }
    if let Some(ob) = &o.open_basedir {
        let generated = crate::config::php::open_basedir(&p, facts);
        let known: Vec<&str> = generated.split(':').collect();
        p.php.extra_open_basedir = ob
            .split(':')
            .filter(|part| !part.is_empty() && !known.contains(part) && crate::config::php::suspicious_open_basedir(part).is_empty())
            .map(str::to_string)
            .collect();
    }

    // Cache: each role as it is, and where Redis is.
    let is_redis = |k: &str| sys(k).is_some_and(|v| v.contains("Redis"));
    p.cache.local_in_redis = is_redis("memcache.local");
    p.cache.distributed = is_redis("memcache.distributed");
    p.cache.locking = is_redis("memcache.locking");
    let redis = o.system_config.get("redis");
    let host = redis.and_then(|r| r.get("host")).and_then(|h| h.as_str()).unwrap_or_default().to_string();
    let port =
        redis.and_then(|r| r.get("port")).and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(6379);
    if let Some(db) = redis.and_then(|r| r.get("dbindex")).and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))) {
        p.cache.dbindex = u32::try_from(db).unwrap_or(0);
    }
    let any_role = p.cache.local_in_redis || p.cache.distributed || p.cache.locking || p.php.sessions_in_redis;
    if !any_role || host.is_empty() {
        p.cache.kind = CacheKind::ApcuOnly;
        p.php.sessions_in_redis = false;
    } else {
        p.cache.socket = host.starts_with('/');
        let local = host == "127.0.0.1" || host == "localhost";
        if host == crate::config::redis::PACKAGE_SOCKET || local && port == 6379 && kind == InstanceKind::Native {
            p.cache.kind = CacheKind::RedisPackage;
        } else if host.contains("/sockets/redis/") || host == "redis" {
            p.cache.kind = CacheKind::RedisContainer;
            if let Some(dir) = host.rsplit_once('/').map(|x| x.0).and_then(|d| d.rsplit_once('/').map(|x| x.0)) {
                p.paths.sockets = dir.to_string();
            }
        } else {
            p.cache.kind = CacheKind::RedisExternal;
            p.cache.external = ncm_api::RedisEndpoint {
                host: if p.cache.socket { String::new() } else { host.clone() },
                port: if p.cache.socket { 0 } else { u16::try_from(port).unwrap_or(6379) },
                socket: if p.cache.socket { host.clone() } else { String::new() },
                password: o.secrets.get("redis.password").copied().unwrap_or(false),
            };
        }
    }
    // Background jobs, URL and cache folder as they are.
    if let Some(mode) = &o.background_mode {
        p.nextcloud.background_mode = mode.clone();
    }
    if let Some(url) = sys("overwrite.cli.url") {
        p.nextcloud.overwrite_cli_url = url;
    }
    if let Some(path) = sys("cache_path") {
        p.nextcloud.cache_path = path;
    }
    if let Some(r) = &o.redis {
        if let Some(policy) = &r.policy {
            p.cache.maxmemory_policy = policy.clone();
        }
        if let Some(m) = r.maxmemory {
            p.cache.maxmemory = if m == 0 { "0".into() } else { format!("{}mb", m >> 20) };
        }
    }

    // Database
    let dbtype = sys("dbtype").unwrap_or_default();
    let dbhost = sys("dbhost").unwrap_or_default();
    if dbtype == "pgsql" {
        p.database.kind = if kind == InstanceKind::Native { DatabaseKind::PostgresqlPackage } else { DatabaseKind::PostgresqlContainer };
    } else if dbhost.contains("mysqld10.sock") || dbhost.contains("mysqld10") {
        p.database.kind = DatabaseKind::Mariadb10Package;
    }
    p.database.socket = dbhost.contains(".sock") || dbhost.contains(":/");
    if dbhost.contains(":/") {
        p.database.host = dbhost.clone();
    }
    // A database socket in a project folder (`<project>/sockets/…`) names the project.
    if let Some(path) = dbhost.split_once(":/").map(|(_, rest)| format!("/{rest}"))
        && let Some(idx) = path.find("/sockets/")
    {
        p.paths.project = path[..idx].to_string();
        p.paths.sockets = format!("{}/sockets", p.paths.project);
        p.paths.backups = format!("{}/backups", p.paths.project);
    }
    // Redis in a project other than the database's: its own project folder.
    if p.cache.kind == CacheKind::RedisContainer
        && let Some(idx) = host.find("/sockets/")
        && host[..idx] != p.paths.project
    {
        p.cache.project = host[..idx].to_string();
    }
    if let Some(name) = sys("dbname") {
        p.database.name = name;
    }
    if let Some(user) = sys("dbuser") {
        p.database.user = user;
    }
    if let Some(db) = &o.database {
        let var = |k: &str| db.variables.get(k).cloned();
        if let Some(v) = var("transaction_isolation").or_else(|| var("tx_isolation")) {
            p.database.transaction_isolation = v;
        }
        if let Some(v) = var("innodb_buffer_pool_size").and_then(|v| v.parse::<u64>().ok()) {
            p.database.buffer_pool_size = crate::units::format_size(v);
        }
        if let Some(v) = var("max_connections").and_then(|v| v.parse().ok()) {
            p.database.max_connections = v;
        }
        if let Some(v) = var("max_allowed_packet").and_then(|v| v.parse::<u64>().ok()) {
            p.database.max_allowed_packet = crate::units::format_size(v);
        }
        p.database.binlog = var("log_bin").is_some_and(|v| v == "ON");
        if let Some(days) = var("binlog_expire_logs_seconds")
            .and_then(|v| v.parse::<u64>().ok())
            .map(|s| s / 86400)
            .or_else(|| var("expire_logs_days").and_then(|v| v.parse::<f64>().ok()).map(|d| d as u64))
        {
            p.database.binlog_expire_days = u32::try_from(days).unwrap_or(u32::MAX);
        }
        if let Some(v) = var("tmp_table_size").and_then(|v| v.parse::<u64>().ok()) {
            p.database.tmp_table_size = crate::units::format_size(v);
        }
        if let Some(v) = var("innodb_log_file_size").and_then(|v| v.parse::<u64>().ok()) {
            p.database.log_file_size = crate::units::format_size(v);
        }
        p.database.slow_log = var("slow_query_log").is_some_and(|v| v == "ON");
        if let Some(v) = var("character_set_server") {
            p.database.character_set = v;
        }
        if let Some(v) = var("collation_server") {
            p.database.collation = v;
        }
    }

    // Sharing and retention
    let app = |key: &str| o.app_config.get(key).cloned();
    p.nextcloud.sharing.user_enumeration = app("core.shareapi_allow_share_dialog_user_enumeration").is_none_or(|v| v == "yes");
    p.nextcloud.sharing.profile_enabled_by_default = app("settings.profile_enabled_by_default").is_none_or(|v| v == "1");
    p.nextcloud.sharing.default_expire_days = if app("core.shareapi_default_expire_date").is_some_and(|v| v == "yes") {
        app("core.shareapi_expire_after_n_days").and_then(|v| v.parse().ok()).unwrap_or(7)
    } else {
        0
    };
    // One Nextcloud misreads is no target: it stays as it is until the user
    // corrects it, and must not keep other changes from being accepted.
    p.nextcloud.sharing.default_quota = app("files.default_quota").filter(|q| crate::units::valid_quota(q)).unwrap_or_default();
    if let Some(v) = sys("activity_expire_days").and_then(|v| v.parse().ok()) {
        p.nextcloud.retention.activity_expire_days = v;
    }
    if let Some(v) = sys("versions_retention_obligation") {
        p.nextcloud.retention.versions = v;
    }
    if let Some(v) = sys("trashbin_retention_obligation") {
        p.nextcloud.retention.trashbin = v;
    }

    // Kernel: keep what is set now for the keys the manager knows.
    p.kernel.values = o
        .sysctl
        .iter()
        .filter(|(k, _)| crate::config::sysctl::ALLOWED.contains(&k.as_str()))
        .filter(|(k, _)| p.kernel.values.contains_key(*k) || o.sysctl_managed)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    if let Some(task) = &o.cron_task {
        p.cron.interval_minutes = task.interval_minutes.max(1);
        p.cron.mail_on_error = task.mail_on_error;
    }
    if let Some(v) = fpm("default_socket_timeout").and_then(|v| v.parse().ok()) {
        p.php.default_socket_timeout = v;
    }
    p.kept = kept_as_found(&p, o, facts);
    p
}

/// Adopting changes nothing: whatever a later plan would write differently
/// from what the installation has is kept as found, until the user takes
/// the manager's recommendation for it.
pub fn kept_as_found(target: &Profile, o: &Observed, facts: &SystemFacts) -> ncm_api::Kept {
    use crate::config::{cron, nextcloud, php};
    let mut p = target.clone();
    p.kept = ncm_api::Kept::default();
    let p = &mut p;
    if p.runtime.kind == RuntimeKind::Native {
        // What the Web Station profile sets; PHP's defaults (such as the
        // package's time zone) count as not set.
        let in_profile = |k: &str| match o.web_profile.as_ref().and_then(|w| w.get("php_settings")) {
            Some(settings) => settings.get(k).is_some(),
            None => o.php_fpm.contains_key(k),
        };
        // PHP values without a field of their own.
        for (k, generated) in php::fpm_settings(p) {
            // A value of its own field was read above; only a missing one is kept.
            if php::FIELD_KEYS.contains(&k.as_str()) && in_profile(&k) {
                continue;
            }
            let found = if in_profile(&k) { o.php_fpm.get(&k).cloned().unwrap_or_default() } else { String::new() };
            if found.trim_matches('"') != generated.trim_matches('"') {
                p.kept.php_ini.insert(k, found);
            }
        }
        if let Some(ob) = o.open_basedir.as_ref().filter(|ob| !ob.is_empty())
            && *ob != php::open_basedir(p, facts)
        {
            p.kept.open_basedir = ob.clone();
        }
        // Parts outside Nextcloud stay as they are, even the manager's own:
        // an adopted target does not know the values they were written with.
        p.kept.leave_php_cli = true;
        p.kept.leave_web_conf = true;
        p.kept.leave_sysctl = true;
    }
    p.kept.leave_containers = true;
    // A task of the user's own stays; without any task there is nothing to keep.
    p.kept.leave_cron = o.cron_task.as_ref().is_some_and(|t| !cron::is_manager_task(&t.name));
    // Nextcloud values the installation does not set stay unset.
    let mut unset: Vec<String> = Vec::new();
    for (key, _, _) in nextcloud::all_system(p).into_iter().chain(nextcloud::all_retention_system(p)) {
        if key[0] != "redis" && !o.system_config.contains_key(&key[0]) && !unset.contains(&key[0]) {
            unset.push(key[0].clone());
        }
    }
    // Without a local cache Nextcloud uses none; the manager would set APCu.
    if !o.system_config.contains_key("memcache.local") {
        unset.push("memcache.local".into());
    }
    for (app, key, _) in nextcloud::all_app(p) {
        if !o.app_config.contains_key(&format!("{app}.{key}")) {
            unset.push(format!("app:{app}.{key}"));
        }
    }
    p.kept.nextcloud_unset = unset;
    std::mem::take(&mut p.kept)
}

/// A Redis container of the user's own project is a Redis the user runs:
/// the manager uses it as it is, with the password it has. From the socket
/// path alone it looks like a container of the manager. A target with
/// another address is a new container the user chose and stays.
pub fn own_redis(p: &mut Profile, o: &Observed) -> bool {
    let redis = o.system_config.get("redis");
    let host = redis.and_then(|r| r.get("host")).and_then(|h| h.as_str()).unwrap_or_default();
    // Only where the target is the Redis in use: a new container the user
    // chose (another address) stays the manager's.
    let same = crate::config::redis::target(p).is_some_and(|t| t.host == host);
    if p.runtime.kind != RuntimeKind::Native || p.cache.kind != CacheKind::RedisContainer || !host.starts_with('/') || !same {
        return false;
    }
    p.cache.kind = CacheKind::RedisExternal;
    p.cache.socket = true;
    p.cache.external = ncm_api::RedisEndpoint {
        host: String::new(),
        port: 0,
        socket: host.to_string(),
        password: o.secrets.get("redis.password").copied().unwrap_or(false),
    };
    true
}

/// The installation's structure (paths, building blocks, address, names)
/// with the values of a template: what "recommended" means for it.
pub fn with_template(o: &Observed, kind: InstanceKind, facts: &SystemFacts, template: TemplateId) -> Profile {
    let current = profile_from(o, kind, facts);
    let mut p = templates::build(if template == TemplateId::Custom { templates::suggested(facts) } else { template }, facts);
    p.runtime = current.runtime.clone();
    p.hostname = current.hostname.clone();
    p.paths = current.paths.clone();
    p.cache.kind = current.cache.kind;
    p.cache.socket = current.cache.socket;
    p.cache.external = current.cache.external.clone();
    p.cache.dbindex = current.cache.dbindex;
    p.cache.project = current.cache.project.clone();
    p.database.kind = current.database.kind;
    p.database.socket = current.database.socket;
    // The socket the installation names is structure, not a value.
    p.database.host = current.database.host.clone();
    p.database.name = current.database.name.clone();
    p.database.user = current.database.user.clone();
    p.php.sessions_in_redis = current.cache.kind != CacheKind::ApcuOnly && p.php.sessions_in_redis;
    p.php.extra_open_basedir = current.php.extra_open_basedir.clone();
    let mut extensions = p.php.extensions.clone();
    for e in &current.php.extensions {
        if !extensions.contains(e) {
            extensions.push(e.clone());
        }
    }
    if current.cache.kind == CacheKind::ApcuOnly {
        extensions.retain(|e| e != "redis");
    }
    p.php.extensions = extensions;
    p.nextcloud.trusted_domains = current.nextcloud.trusted_domains.clone();
    if !current.nextcloud.trusted_proxies.is_empty() {
        p.nextcloud.trusted_proxies = current.nextcloud.trusted_proxies.clone();
    }
    for (field, value) in [
        (&mut p.nextcloud.default_phone_region, &current.nextcloud.default_phone_region),
        (&mut p.nextcloud.default_language, &current.nextcloud.default_language),
        (&mut p.nextcloud.default_locale, &current.nextcloud.default_locale),
    ] {
        if !value.is_empty() {
            field.clone_from(value);
        }
    }
    p.nextcloud.sharing.default_quota = match o.app_config.get("files.default_quota") {
        Some(q) if !crate::units::valid_quota(q) => crate::units::repaired_quota(q).unwrap_or_else(|| "none".into()),
        _ => current.nextcloud.sharing.default_quota.clone(),
    };
    p.web.max_request_workers = templates::apache_workers(p.php.fpm.max_children);
    p.template = template;
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn adopts_what_is_there() {
        let mut o = Observed {
            installed: true,
            webroot: "/volume1/web/cloud".into(),
            datadirectory: Some("/volume1/other/cloud-data".into()),
            ..Observed::default()
        };
        o.system_config.insert("overwrite.cli.url".into(), json!("https://cloud.example.com"));
        o.system_config.insert("trusted_domains".into(), json!(["cloud.example.com", "192.0.2.5"]));
        o.system_config.insert("memcache.locking".into(), json!("\\OC\\Memcache\\Redis"));
        o.system_config.insert("redis".into(), json!({"host": "/volume1/docker/stack/sockets/redis/redis.sock", "port": 0}));
        o.system_config.insert("dbhost".into(), json!("localhost:/volume1/docker/stack/sockets/mysqld/mysqld.sock"));
        o.system_config.insert("loglevel".into(), json!(1));
        o.php_fpm.insert("memory_limit".into(), "2G".into());
        o.php_fpm.insert("session.save_handler".into(), "redis".into());
        o.app_config.insert("files.default_quota".into(), "200,3 MB".into());
        let facts = SystemFacts { memory_mb: 8192, ..SystemFacts::default() };
        let p = profile_from(&o, InstanceKind::Native, &facts);
        assert_eq!(p.template, TemplateId::Custom);
        assert_eq!(p.hostname, "cloud.example.com");
        assert_eq!(p.paths.webroot, "/volume1/web/cloud");
        assert_eq!(p.paths.data, "/volume1/other/cloud-data");
        assert_eq!(p.php.memory_limit, "2G");
        assert!(p.php.sessions_in_redis);
        assert_eq!(p.cache.kind, CacheKind::RedisContainer);
        assert!(p.cache.socket);
        assert_eq!(p.paths.sockets, "/volume1/docker/stack/sockets");
        assert!(p.database.socket);
        assert_eq!(p.nextcloud.loglevel, 1);
        // The odd quota is no target: adopting changes nothing, and the
        // recommendation is what was meant.
        assert_eq!(p.nextcloud.sharing.default_quota, "");
        let rec = with_template(&o, InstanceKind::Native, &facts, TemplateId::Recommended);
        assert_eq!(rec.nextcloud.sharing.default_quota, "200.3 MB");
        assert!(crate::validate::validate(&p, &facts).issues.iter().all(|i| i.message != "valid-quota"));
        assert_eq!(p.nextcloud.trusted_domains.len(), 2);

        // The same socket, but the container belongs to a project of the user.
        o.secrets.insert("redis.password".into(), true);
        let mut own = p.clone();
        assert!(own_redis(&mut own, &o));
        assert_eq!(own.cache.kind, CacheKind::RedisExternal);
        assert_eq!(own.cache.external.socket, "/volume1/docker/stack/sockets/redis/redis.sock");
        assert!(own.cache.external.password);
        // Same address, and the password is the user's, not the manager's.
        let (before, after) = (crate::config::redis::target(&p).unwrap(), crate::config::redis::target(&own).unwrap());
        assert_eq!(before.host, after.host);
        assert_eq!(after.secret, Some(crate::config::secret::REDIS_EXTERNAL));
        // A new container the user chose as target is left alone.
        let mut chosen = p.clone();
        chosen.cache.project = "/volume1/docker/nextcloud-redis".into();
        assert!(!own_redis(&mut chosen, &o));
    }
}
