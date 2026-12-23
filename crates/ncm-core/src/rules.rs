//! Checks: what the system looks like compared to the profile and to
//! what Nextcloud on DSM needs. Each finding names the fix that the plan
//! turns into concrete changes.

use std::collections::BTreeMap;

use ncm_api::{CacheKind, DatabaseKind, Finding, Group, Observed, Profile, RuntimeKind, Severity, SystemFacts, WebServer};

use crate::config::{nextcloud, php};
use crate::parts;
use crate::units::parse_size;
use crate::validate::is_inside;

const MB: u64 = 1 << 20;

/// From this many PHP values missing in the profile on, it lost them; fewer
/// may be a target that is not applied yet.
const LOST_VALUES: usize = 5;

/// What a finding's fix does; the plan maps it to changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fix {
    PhpProfile,
    PhpCli,
    ApacheConf,
    NginxConf,
    Sysctl,
    NextcloudConfig,
    CronTask,
    Permissions,
    RemoveEaDir,
    DbIndices,
    DbConfig,
    RedisConfig,
    /// Change the Redis source or roles (settings page).
    RedisSwitch,
    /// PHP values of the settings page; the rest of the Web Station
    /// profile (extensions, open_basedir, workers) stays as it is.
    SettingsPhp,
    /// The Nextcloud values of the settings page only.
    SettingsNextcloud,
    WebService,
    MaintenanceOff,
    /// `redis` in the list of extensions Web Station offers.
    ExtensionList,
    /// The extension `redis` in the PHP profile of the website.
    FpmRedis,
}

impl Fix {
    pub fn key(self) -> &'static str {
        match self {
            Self::PhpProfile => "php-profile",
            Self::PhpCli => "php-cli",
            Self::ApacheConf => "apache-conf",
            Self::NginxConf => "nginx-conf",
            Self::Sysctl => "sysctl",
            Self::NextcloudConfig => "nc-config",
            Self::CronTask => "cron-task",
            Self::Permissions => "permissions",
            Self::RemoveEaDir => "eadir",
            Self::DbIndices => "db-indices",
            Self::DbConfig => "db-config",
            Self::RedisConfig => "redis-config",
            Self::RedisSwitch => "redis-switch",
            Self::SettingsPhp => "settings-php",
            Self::SettingsNextcloud => "settings-nextcloud",
            Self::WebService => "web-service",
            Self::MaintenanceOff => "maintenance-off",
            Self::ExtensionList => "extension-list",
            Self::FpmRedis => "fpm-redis",
        }
    }

    /// Changes that need the password again. Every fix runs through the
    /// root helper (even a PHP setting can run code there), so a caller
    /// without a fresh password check must never reach it: all of them.
    pub fn dangerous(self) -> bool {
        true
    }
}

/// A finding with its fix.
#[derive(Debug, Clone)]
pub struct Rated {
    pub finding: Finding,
    pub fix: Option<Fix>,
}

struct Ctx<'a> {
    o: &'a Observed,
    p: &'a Profile,
    facts: &'a SystemFacts,
    out: Vec<Rated>,
}

impl Ctx<'_> {
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        id: &str,
        group: Group,
        severity: Severity,
        current: Option<String>,
        wanted: Option<String>,
        fix: Option<Fix>,
        args: &[(&str, String)],
    ) {
        self.out.push(Rated {
            finding: Finding {
                id: id.into(),
                group,
                severity,
                title: format!("finding-{}", id.replace(['.', '_'], "-")),
                args: args.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect::<BTreeMap<_, _>>(),
                current,
                wanted,
                fixable: fix.is_some(),
                needs_step_up: fix.is_some_and(Fix::dangerous),
                own_choice: false,
                settings: Vec::new(),
                guide: None,
                own_service: None,
            },
            fix,
        });
    }

    /// A passed check, so the overview can show what is fine.
    fn ok(&mut self, id: &str, group: Group) {
        self.add(id, group, Severity::Ok, None, None, None, &[]);
    }

    fn sys(&self, key: &str) -> Option<String> {
        self.o.system_config.get(key).map(|v| match v {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        })
    }

    fn fpm(&self, key: &str) -> Option<&str> {
        self.o.php_fpm.get(key).map(String::as_str)
    }

    fn native(&self) -> bool {
        self.p.runtime.kind == RuntimeKind::Native
    }
}

/// All checks for one installation.
pub fn check(o: &Observed, p: &Profile, facts: &SystemFacts) -> Vec<Rated> {
    let mut c = Ctx { o, p, facts, out: Vec::new() };
    if !o.installed {
        c.add("nc.not_installed", Group::AfterUpdate, Severity::Critical, None, None, None, &[]);
        return c.out;
    }
    performance(&mut c);
    database(&mut c);
    services(&mut c);
    security(&mut c);
    logs(&mut c);
    after_update(&mut c);
    c.out
}

fn performance(c: &mut Ctx<'_>) {
    let g = Group::Performance;
    match c.sys("memcache.local") {
        Some(v) if v.contains("APCu") || v.contains("Redis") => c.ok("perf.memcache_local", g),
        current => c.add(
            "perf.memcache_local",
            g,
            Severity::Warning,
            current,
            Some("\\OC\\Memcache\\APCu".into()),
            Some(Fix::NextcloudConfig),
            &[],
        ),
    }
    if c.p.cache.kind != CacheKind::ApcuOnly {
        // Only the roles the user wants Redis for.
        let locking = c.sys("memcache.locking");
        let distributed = c.sys("memcache.distributed");
        let has = |v: &Option<String>| v.as_deref().is_some_and(|v| v.contains("Redis"));
        let wanted = c.p.cache.locking || c.p.cache.distributed;
        if !wanted || ((!c.p.cache.locking || has(&locking)) && (!c.p.cache.distributed || has(&distributed))) {
            c.ok("perf.memcache_redis", g);
        } else {
            c.add(
                "perf.memcache_redis",
                g,
                Severity::Warning,
                locking,
                Some("\\OC\\Memcache\\Redis".into()),
                Some(Fix::NextcloudConfig),
                &[],
            );
        }
    }
    if !c.native() {
        return;
    }
    // PHP-FPM profile
    let wanted_mem = parse_size(&c.p.php.memory_limit).unwrap_or(512 * MB);
    match c.fpm("memory_limit").map(|v| (v, parse_size(v))) {
        Some((_, None)) => c.ok("perf.php_memory", g), // -1 = unlimited
        Some((v, Some(m))) if m < 512 * MB => {
            c.add("perf.php_memory", g, Severity::Warning, Some(v.into()), Some(c.p.php.memory_limit.clone()), Some(Fix::PhpProfile), &[]);
        }
        Some((v, Some(m))) if m < wanted_mem => {
            c.add("perf.php_memory", g, Severity::Info, Some(v.into()), Some(c.p.php.memory_limit.clone()), Some(Fix::PhpProfile), &[]);
        }
        Some(_) => c.ok("perf.php_memory", g),
        None => {}
    }
    match c.fpm("output_buffering") {
        // PHP reports `off` as an empty value.
        Some(v) if v.eq_ignore_ascii_case("off") || v.is_empty() => c.ok("perf.output_buffering", g),
        Some(v) => c.add("perf.output_buffering", g, Severity::Warning, Some(v.into()), Some("off".into()), Some(Fix::PhpProfile), &[]),
        None => {}
    }
    if let Some(v) = c.fpm("opcache.memory_consumption") {
        let current: u32 = v.parse().unwrap_or(0);
        if current < 128 {
            c.add(
                "perf.opcache_memory",
                g,
                Severity::Warning,
                Some(v.into()),
                Some(c.p.php.opcache_memory_mb.to_string()),
                Some(Fix::PhpProfile),
                &[],
            );
        } else if current < c.p.php.opcache_memory_mb {
            c.add(
                "perf.opcache_memory",
                g,
                Severity::Info,
                Some(v.into()),
                Some(c.p.php.opcache_memory_mb.to_string()),
                Some(Fix::PhpProfile),
                &[],
            );
        } else {
            c.ok("perf.opcache_memory", g);
        }
    }
    if let Some(v) = c.fpm("opcache.interned_strings_buffer") {
        if v.parse::<u32>().unwrap_or(0) < 16 {
            c.add(
                "perf.opcache_interned",
                g,
                Severity::Warning,
                Some(v.into()),
                Some(c.p.php.opcache_interned_strings_mb.to_string()),
                Some(Fix::PhpProfile),
                &[],
            );
        } else {
            c.ok("perf.opcache_interned", g);
        }
    }
    if let Some(fpm) = &c.o.fpm {
        if fpm.max_children < 8 {
            c.add(
                "perf.fpm_workers",
                g,
                Severity::Warning,
                Some(fpm.max_children.to_string()),
                Some(c.p.php.fpm.max_children.max(8).to_string()),
                // With the same number as target there is nothing to write.
                (c.p.php.fpm.max_children >= 8).then_some(Fix::PhpProfile),
                &[],
            );
        } else if fpm.max_children != c.p.php.fpm.max_children {
            c.add(
                "perf.fpm_workers",
                g,
                Severity::Info,
                Some(fpm.max_children.to_string()),
                Some(c.p.php.fpm.max_children.to_string()),
                Some(Fix::PhpProfile),
                &[],
            );
        } else {
            c.ok("perf.fpm_workers", g);
        }
    }
    if c.p.runtime.web_server == WebServer::Apache {
        let lacking = parts::web_conf(c.o, c.p).into_iter().find(|d| d.name == "MaxRequestWorkers");
        if c.o.apache_user_conf_managed || lacking.is_none() {
            c.ok("perf.apache_workers", g);
        } else {
            c.add(
                "perf.apache_workers",
                g,
                Severity::Info,
                Some(lacking.and_then(|d| d.current).unwrap_or_else(|| "150 → 128".into())),
                Some(c.p.web.max_request_workers.to_string()),
                Some(Fix::ApacheConf),
                &[],
            );
        }
    }
    // Command line
    let cli_ext = &c.o.php_extensions_cli;
    let uses_apcu = c.sys("memcache.local").is_some_and(|v| v.contains("APCu"));
    let uses_redis = c.sys("memcache.locking").is_some_and(|v| v.contains("Redis"));
    let missing: Vec<&str> = [("apcu", uses_apcu), ("redis", uses_redis)]
        .iter()
        .filter(|(ext, used)| *used && !cli_ext.iter().any(|e| e == ext))
        .map(|(ext, _)| *ext)
        .collect();
    if !cli_ext.is_empty() {
        if missing.is_empty() && c.o.php_cli.get("apc.enable_cli").is_none_or(|v| v == "1" || !uses_apcu) {
            c.ok("perf.cli_extensions", g);
        } else {
            let missing = if missing.is_empty() { "apc.enable_cli".to_string() } else { missing.join(", ") };
            c.add("perf.cli_extensions", g, Severity::Critical, None, None, Some(Fix::PhpCli), &[("missing", missing)]);
        }
    }
    if let Some(v) = c.o.php_cli.get("memory_limit") {
        if parse_size(v).is_some_and(|m| m < 512 * MB) {
            c.add("perf.cli_memory", g, Severity::Warning, Some(v.clone()), Some(c.p.php.cli_memory_limit.clone()), Some(Fix::PhpCli), &[]);
        } else {
            c.ok("perf.cli_memory", g);
        }
    }
    if crate::config::redis::sessions(c.p) {
        match c.fpm("session.save_handler") {
            Some("redis") => c.ok("perf.redis_sessions", g),
            current => c.add(
                "perf.redis_sessions",
                g,
                Severity::Warning,
                current.map(str::to_string),
                Some("redis".into()),
                Some(Fix::PhpProfile),
                &[],
            ),
        }
    }
    let tz = if c.p.php.timezone.is_empty() { c.facts.timezone.clone() } else { c.p.php.timezone.clone() };
    if !tz.is_empty() {
        match c.fpm("date.timezone") {
            // Zones with the same rules today (Berlin and Amsterdam) are the same.
            Some(v) if crate::tz::same(v, &tz, c.facts) => c.ok("perf.timezone", g),
            current => c.add("perf.timezone", g, Severity::Info, current.map(str::to_string), Some(tz.clone()), Some(Fix::PhpProfile), &[]),
        }
    }
    if c.p.cache.kind != CacheKind::ApcuOnly {
        match c.o.sysctl.get("vm.overcommit_memory") {
            Some(v) if v == "1" => c.ok("perf.overcommit", g),
            Some(v) => c.add("perf.overcommit", g, Severity::Info, Some(v.clone()), Some("1".into()), Some(Fix::Sysctl), &[]),
            None => {}
        }
    }
    if let Some(rt) = &c.o.runtime {
        if rt.opcache_used_percent.is_some_and(|u| u > 90.0) || rt.opcache_oom_restarts.is_some_and(|n| n > 0) {
            c.add("perf.opcache_full", g, Severity::Warning, rt.opcache_used_percent.map(|u| format!("{u:.0} %")), None, None, &[]);
        }
        if rt.interned_used_percent.is_some_and(|u| u > 90.0) {
            c.add("perf.interned_full", g, Severity::Warning, rt.interned_used_percent.map(|u| format!("{u:.0} %")), None, None, &[]);
        }
        if rt.apcu_used_percent.is_some_and(|u| u > 90.0) {
            c.add("perf.apcu_full", g, Severity::Warning, rt.apcu_used_percent.map(|u| format!("{u:.0} %")), None, None, &[]);
        }
    }
    if let Some(r) = &c.o.redis {
        redis_memory(c, r);
    }
    memory_budget(c);
}

/// Usual memory of one PHP-FPM worker for Nextcloud (not `memory_limit`,
/// which is only the ceiling of a single request).
const WORKER_MB: u64 = 64;

/// What the NAS's memory has to hold: a single request must not be allowed
/// more than the NAS has, and the reservations together must leave room.
fn memory_budget(c: &mut Ctx<'_>) {
    let g = Group::Performance;
    let ram = c.facts.memory_mb * MB;
    if ram == 0 {
        return;
    }
    if c.native()
        && let Some(v) = c.fpm("memory_limit")
    {
        let unbounded = v.trim() == "-1";
        if unbounded || parse_size(v).is_some_and(|m| m > ram) {
            c.add(
                "perf.php_memory_over_ram",
                g,
                Severity::Warning,
                Some(v.to_string()),
                Some(c.p.php.memory_limit.clone()),
                Some(Fix::PhpProfile),
                &[("ram", crate::units::format_size(ram))],
            );
        } else {
            c.ok("perf.php_memory_over_ram", g);
        }
    }
    // occ and cron.php: one file for every installation with this PHP.
    if c.native()
        && let Some(v) = c.o.php_cli.get("memory_limit")
    {
        if v.trim() == "-1" || parse_size(v).is_some_and(|m| m > ram) {
            let file = crate::config::cli_ini::effective(c.o.php_cli_files.as_deref().unwrap_or_default(), "memory_limit")
                .map_or_else(|| "php.ini".to_string(), |(_, file)| file.to_string());
            c.add(
                "perf.cli_memory_over_ram",
                g,
                Severity::Warning,
                Some(v.clone()),
                None,
                Some(Fix::PhpCli),
                &[("ram", crate::units::format_size(ram)), ("file", file)],
            );
        } else {
            c.ok("perf.cli_memory_over_ram", g);
        }
    }
    let mut parts: Vec<(&str, u64)> = Vec::new();
    if c.native() {
        let mb = |k: &str| c.fpm(k).and_then(|v| v.parse::<u64>().ok()).map(|v| v * MB);
        parts.push(("OPcache", mb("opcache.memory_consumption").unwrap_or(0)));
        parts.push(("APCu", c.fpm("apc.shm_size").and_then(parse_size).unwrap_or(0)));
        parts.push(("PHP-FPM", c.o.fpm.as_ref().map_or(0, |f| u64::from(f.max_children) * WORKER_MB * MB)));
    }
    if let Some(db) = &c.o.database {
        parts.push(("MariaDB", db.variables.get("innodb_buffer_pool_size").and_then(|v| v.parse().ok()).unwrap_or(0)));
    }
    if let Some(r) = &c.o.redis {
        parts.push(("Redis", r.maxmemory.unwrap_or(0)));
    }
    let total: u64 = parts.iter().map(|(_, b)| b).sum();
    if total == 0 {
        return;
    }
    let pct = total * 100 / ram;
    let list =
        parts.iter().filter(|(_, b)| *b > 0).map(|(n, b)| format!("{n} {}", crate::units::format_size(*b))).collect::<Vec<_>>().join(", ");
    let args = [("percent", pct.to_string()), ("ram", crate::units::format_size(ram)), ("parts", list)];
    match pct {
        90.. => c.add("perf.memory_budget", g, Severity::Warning, Some(format!("{pct} %")), None, None, &args),
        75..=89 => c.add("perf.memory_budget", g, Severity::Info, Some(format!("{pct} %")), None, None, &args),
        _ => c.ok("perf.memory_budget", g),
    }
}

/// Redis keeps file locks and sessions besides the cache. With
/// `noeviction` a full Redis refuses new keys instead of dropping a lock:
/// it needs room, and a warning before it is full.
fn redis_memory(c: &mut Ctx<'_>, r: &ncm_api::RedisInfo) {
    let g = Group::Performance;
    let pct = |u: u64, m: u64| u * 100 / m.max(1);
    match (r.used_memory, r.maxmemory) {
        (_, Some(0)) => c.add(
            "perf.redis_unlimited",
            g,
            Severity::Info,
            Some("0".into()),
            Some(c.p.cache.maxmemory.clone()),
            Some(Fix::RedisConfig),
            &[],
        ),
        (Some(u), Some(m)) if pct(u, m) >= 80 => c.add(
            "perf.redis_memory",
            g,
            if pct(u, m) >= 95 { Severity::Critical } else { Severity::Warning },
            Some(format!("{} %", pct(u, m))),
            Some(c.p.cache.maxmemory.clone()),
            Some(Fix::RedisConfig),
            &[("percent", pct(u, m).to_string())],
        ),
        (Some(_), Some(_)) => c.ok("perf.redis_memory", g),
        _ => {}
    }
    let keeps_state = c.p.cache.locking || crate::config::redis::sessions(c.p);
    match r.policy.as_deref() {
        Some("noeviction") | None => {}
        Some(p) if keeps_state => c.add(
            "perf.redis_eviction",
            g,
            Severity::Warning,
            Some(p.to_string()),
            Some("noeviction".into()),
            Some(Fix::RedisConfig),
            &[("policy", p.to_string())],
        ),
        Some(_) => {}
    }
}

/// Newer images for the database and Redis containers.
fn services(c: &mut Ctx<'_>) {
    for u in &c.o.service_updates {
        let group = if u.service == ncm_api::ServiceKind::Database { Group::Database } else { Group::Performance };
        c.add(
            crate::images::finding_id(u.service),
            group,
            Severity::Info,
            Some(u.from.clone()),
            Some(u.to.clone()),
            None,
            &[("container", u.container.clone()), ("image", u.image.clone())],
        );
    }
}

fn database(c: &mut Ctx<'_>) {
    let g = Group::Database;
    if c.o.db_missing.is_empty() {
        c.ok("db.missing_indices", g);
    } else {
        c.add(
            "db.missing_indices",
            g,
            Severity::Warning,
            Some(c.o.db_missing.len().to_string()),
            Some("0".into()),
            Some(Fix::DbIndices),
            &[("count", c.o.db_missing.len().to_string())],
        );
    }
    if let Some(error) = &c.o.database_error {
        c.add("db.unreachable", g, Severity::Warning, Some(error.clone()), None, None, &[]);
    }
    let Some(db) = &c.o.database else { return };
    let managed = matches!(c.p.database.kind, DatabaseKind::MariadbContainer | DatabaseKind::Mariadb10Package);
    if let Some(v) = db.variables.get("transaction_isolation").or_else(|| db.variables.get("tx_isolation")) {
        if v == "READ-COMMITTED" {
            c.ok("db.transaction_isolation", g);
        } else {
            c.add(
                "db.transaction_isolation",
                g,
                Severity::Warning,
                Some(v.clone()),
                Some("READ-COMMITTED".into()),
                managed.then_some(Fix::DbConfig),
                &[],
            );
        }
    }
    if let Some(v) = db.variables.get("innodb_buffer_pool_size").and_then(|v| v.parse::<u64>().ok()) {
        let wanted = parse_size(&c.p.database.buffer_pool_size).unwrap_or(256 * MB);
        if v < 256 * MB {
            c.add(
                "db.buffer_pool",
                g,
                Severity::Warning,
                Some(crate::units::format_size(v)),
                // An adopted target may be this small itself.
                Some(if wanted < 256 * MB { "256M".into() } else { c.p.database.buffer_pool_size.clone() }),
                managed.then_some(Fix::DbConfig),
                &[],
            );
        } else if v < wanted {
            c.add(
                "db.buffer_pool",
                g,
                Severity::Info,
                Some(crate::units::format_size(v)),
                Some(c.p.database.buffer_pool_size.clone()),
                managed.then_some(Fix::DbConfig),
                &[],
            );
        } else {
            c.ok("db.buffer_pool", g);
        }
    }
    if let Some(v) = db.variables.get("character_set_server")
        && !v.starts_with("utf8mb4")
    {
        c.add("db.charset", g, Severity::Warning, Some(v.clone()), Some("utf8mb4".into()), managed.then_some(Fix::DbConfig), &[]);
    }
    if db.variables.get("log_bin").is_some_and(|v| v == "ON")
        && db.variables.get("binlog_expire_logs_seconds").is_some_and(|v| v == "0")
        && db.variables.get("expire_logs_days").is_none_or(|v| v == "0" || v == "0.000000")
    {
        c.add("db.binlog_forever", g, Severity::Warning, Some("ON".into()), None, managed.then_some(Fix::DbConfig), &[]);
    }
    let slow = crate::advisor::slow(db);
    if crate::advisor::counts_unindexed(db) {
        // Nextcloud warns about it, whether or not there is a log.
        let severity = if slow.is_some() { Severity::Warning } else { Severity::Info };
        if slow.is_some() || db.variables.get("slow_query_log").is_some_and(|v| v == "ON") {
            c.add("db.slow_log_noise", g, severity, Some("ON".into()), Some("OFF".into()), managed.then_some(Fix::DbConfig), &[]);
        }
    }
    match slow.map(|a| (a.verdict, a.value)) {
        Some((ncm_api::DatabaseVerdict::Slow, percent)) => c.add(
            "db.slow_queries",
            g,
            Severity::Warning,
            Some(format!("{percent:.2} %")),
            Some(format!("< {} %", crate::advisor::SLOW_PERCENT)),
            None,
            &[],
        ),
        Some((ncm_api::DatabaseVerdict::Earlier, percent)) => {
            c.add("db.slow_counter", g, Severity::Info, Some(format!("{percent:.2} %")), None, None, &[]);
        }
        _ => {}
    }
    if let Some(version) = &db.version
        && let Some(problem) = crate::versions::database_support(&db.kind, version, c.o.nextcloud_version.as_deref())
    {
        c.add("db.version", g, problem.1, Some(version.clone()), Some(problem.0.clone()), None, &[("minimum", problem.0)]);
    }
    if c.p.database.kind == DatabaseKind::Mariadb10Package {
        c.add("db.mariadb10_package", g, Severity::Info, db.version.clone(), None, None, &[]);
    }
}

fn security(c: &mut Ctx<'_>) {
    let g = Group::Security;
    match c.sys("overwriteprotocol") {
        Some(v) if v == "https" => c.ok("sec.https", g),
        current => c.add("sec.https", g, Severity::Warning, current, Some("https".into()), Some(Fix::NextcloudConfig), &[]),
    }
    let domains: Vec<String> =
        c.o.system_config
            .get("trusted_domains")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
    if !c.p.hostname.is_empty() && !domains.contains(&c.p.hostname) {
        c.add(
            "sec.trusted_domains",
            g,
            Severity::Warning,
            Some(domains.join(", ")),
            Some(c.p.hostname.clone()),
            Some(Fix::NextcloudConfig),
            &[],
        );
    } else if !domains.is_empty() {
        c.ok("sec.trusted_domains", g);
    }
    let proxies: Vec<String> =
        c.o.system_config
            .get("trusted_proxies")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
    let wide: Vec<&String> = proxies.iter().filter(|p| p.contains("/0") || p.ends_with("/8") || p.ends_with("/16")).collect();
    if !wide.is_empty() {
        c.add(
            "sec.trusted_proxies",
            g,
            Severity::Warning,
            Some(proxies.join(", ")),
            Some(c.p.nextcloud.trusted_proxies.join(", ")),
            Some(Fix::NextcloudConfig),
            &[],
        );
    }
    if let Some(portal) = &c.o.portal {
        if portal.https && portal.hsts {
            c.ok("sec.hsts", g);
        } else {
            c.add(
                "sec.hsts",
                g,
                Severity::Warning,
                Some(format!("https={} hsts={}", portal.https, portal.hsts)),
                Some("https, hsts".into()),
                Some(Fix::WebService),
                &[],
            );
        }
    }
    if let Some(perm) = &c.o.permissions {
        let config_open = perm.config_mode.chars().last().is_some_and(|ch| ch != '0');
        if config_open {
            c.add(
                "sec.config_readable",
                g,
                Severity::Critical,
                Some(perm.config_mode.clone()),
                Some("640".into()),
                Some(Fix::Permissions),
                &[],
            );
        }
        if perm.hardened {
            c.ok("sec.permissions", g);
        } else {
            c.add(
                "sec.permissions",
                g,
                Severity::Info,
                Some(format!("{} {}", perm.webroot_owner, perm.webroot_mode)),
                Some("root:http 750".into()),
                Some(Fix::Permissions),
                &[("count", perm.world_readable.to_string())],
            );
        }
    }
    if c.native() {
        if let Some(ob) = &c.o.open_basedir {
            let bad = php::suspicious_open_basedir(ob);
            if bad.is_empty() {
                c.ok("sec.open_basedir_typo", g);
            } else {
                c.add(
                    "sec.open_basedir_typo",
                    g,
                    Severity::Critical,
                    Some(bad.join(", ")),
                    None,
                    Some(Fix::PhpProfile),
                    &[("parts", bad.join(", "))],
                );
            }
            if let Some(data) = &c.o.datadirectory {
                let covered = ob.split(':').any(|part| !part.is_empty() && is_inside(data, part));
                if !covered {
                    c.add("sec.open_basedir_data", g, Severity::Critical, None, Some(data.clone()), Some(Fix::PhpProfile), &[]);
                }
            }
        }
        if let Some(data) = &c.o.datadirectory {
            if is_inside(data, &c.o.webroot) {
                let severity = if c.p.runtime.web_server == WebServer::Nginx { Severity::Critical } else { Severity::Warning };
                c.add("sec.data_in_webroot", g, severity, Some(data.clone()), None, None, &[]);
            } else {
                c.ok("sec.data_in_webroot", g);
            }
        }
        if c.p.runtime.web_server == WebServer::Nginx {
            if c.o.nginx_user_conf_managed {
                c.ok("sec.nginx_rules", g);
            } else {
                c.add("sec.nginx_rules", g, Severity::Critical, None, None, Some(Fix::NginxConf), &[]);
            }
        }
    }
    if let Some(r) = &c.o.redis {
        if r.password_set {
            c.ok("sec.redis_password", g);
        } else {
            c.add("sec.redis_password", g, Severity::Critical, None, None, Some(Fix::RedisConfig), &[]);
        }
    }
    if c.o.app_config.get("core.shareapi_allow_share_dialog_user_enumeration").is_none_or(|v| v == "yes")
        && !c.p.nextcloud.sharing.user_enumeration
    {
        c.add("sec.user_enumeration", g, Severity::Info, Some("yes".into()), Some("no".into()), Some(Fix::NextcloudConfig), &[]);
    }
    if let Some(quota) = c.o.app_config.get("files.default_quota")
        && !crate::units::valid_quota(quota)
    {
        let meant = crate::units::repaired_quota(quota).unwrap_or_else(|| "none".into());
        c.add("sec.quota_format", g, Severity::Warning, Some(quota.clone()), Some(meant), Some(Fix::SettingsNextcloud), &[]);
    }
    for check in &c.o.setup_checks {
        if check.severity == "error" {
            c.add(
                "sec.setup_check",
                g,
                Severity::Warning,
                Some(check.name.clone()),
                None,
                None,
                &[("name", check.name.clone()), ("category", check.category.clone())],
            );
        }
    }
}

fn logs(c: &mut Ctx<'_>) {
    let g = Group::Logs;
    match c.sys("loglevel").and_then(|v| v.parse::<u32>().ok()) {
        Some(level) if level < 2 => {
            c.add("logs.loglevel", g, Severity::Warning, Some(level.to_string()), Some("2".into()), Some(Fix::NextcloudConfig), &[])
        }
        _ => c.ok("logs.loglevel", g),
    }
    if c.sys("log_rotate_size").is_some_and(|v| v == "0") {
        c.add(
            "logs.rotation",
            g,
            Severity::Warning,
            Some("0".into()),
            Some(c.p.nextcloud.log_rotate_size.to_string()),
            Some(Fix::NextcloudConfig),
            &[],
        );
    }
    let Some(summary) = &c.o.log else { return };
    for group in &summary.groups {
        // Nothing new for a week, or another website: listed on the page only.
        if group.old || group.site == "other" {
            continue;
        }
        let mut args = vec![
            ("source", group.source.clone()),
            ("kind", group.kind.clone()),
            ("sample", group.sample.clone()),
            ("count", group.count.to_string()),
            ("day", group.day.to_string()),
            ("key", group.key.clone()),
            ("site", group.site.clone()),
        ];
        args.extend(group.first.map(|t| ("first", t.to_string())));
        args.extend(group.last.map(|t| ("last", t.to_string())));
        let serious = matches!(group.level.as_str(), "error" | "fatal" | "critical" | "crit" | "3" | "4");
        let (id, severity, fix) = match group.kind.as_str() {
            "favicon-missing" => ("logs.harmless", Severity::Info, Some(Fix::ApacheConf)),
            _ if group.harmless => continue,
            "fpm-socket-missing" => ("logs.fpm_socket", Severity::Warning, None),
            _ if serious && group.count >= 3 => ("logs.errors", Severity::Info, None),
            _ => continue,
        };
        c.add(id, g, severity, None, None, fix, &args);
    }
}

/// Apache has the limits and timeouts: from the manager's block or from
/// lines of the user's own.
fn web_conf_in_place(c: &Ctx<'_>) -> bool {
    c.o.apache_user_conf_managed || parts::web_conf(c.o, c.p).is_empty()
}

fn after_update(c: &mut Ctx<'_>) {
    let g = Group::AfterUpdate;
    if c.o.maintenance {
        c.add("upd.maintenance", g, Severity::Warning, Some("on".into()), Some("off".into()), Some(Fix::MaintenanceOff), &[]);
    }
    if c.o.needs_db_upgrade {
        c.add("upd.db_upgrade", g, Severity::Critical, None, None, None, &[]);
    }
    if c.native() {
        let uses_redis_ext = c.o.php_extensions_fpm.iter().any(|e| e == "redis") || c.p.cache.kind != CacheKind::ApcuOnly;
        match c.o.redis_in_extension_list {
            Some(false) if uses_redis_ext => {
                c.add("upd.redis_extension_list", g, Severity::Warning, None, None, Some(Fix::ExtensionList), &[])
            }
            Some(_) => c.ok("upd.redis_extension_list", g),
            None => {}
        }
        // Saving the profile in Web Station without `redis` in its list
        // takes the extension away: every page fails.
        let names_redis =
            ["memcache.local", "memcache.distributed", "memcache.locking"].iter().any(|k| c.sys(k).is_some_and(|v| v.contains("Redis")))
                || c.fpm("session.save_handler") == Some("redis");
        if names_redis && !c.o.php_extensions_fpm.is_empty() {
            if c.o.php_extensions_fpm.iter().any(|e| e == "redis") {
                c.ok("upd.fpm_redis", g);
            } else {
                c.add("upd.fpm_redis", g, Severity::Critical, None, None, Some(Fix::FpmRedis), &[]);
            }
        }
        // An adoption keeps what the profile does not set, so the target
        // names only values that were there: many missing at once are lost.
        let settings = c.o.web_profile.as_ref().and_then(|w| w.get("php_settings")).and_then(serde_json::Value::as_object);
        if let Some(settings) = settings {
            let lost: Vec<String> = php::fpm_settings(c.p).into_keys().filter(|k| !settings.contains_key(k)).collect();
            if lost.len() >= LOST_VALUES {
                let count = lost.len().to_string();
                c.add("upd.php_profile_lost", g, Severity::Critical, None, None, Some(Fix::SettingsPhp), &[("count", count)]);
            } else {
                c.ok("upd.php_profile_lost", g);
            }
        }
        if !c.p.kernel.values.is_empty() {
            let missing: Vec<String> = parts::kernel(c.o, &c.p.kernel.values).into_iter().map(|d| d.name).collect();
            if missing.is_empty() {
                c.ok("upd.sysctl", g);
            } else {
                c.add(
                    "upd.sysctl",
                    g,
                    Severity::Warning,
                    Some(missing.join(", ")),
                    None,
                    Some(Fix::Sysctl),
                    &[("keys", missing.join(", "))],
                );
            }
        }
        // Values the manager left to another file can go with that file.
        if !c.p.kept.leave_php_cli {
            let gone: Vec<String> = parts::php_cli(c.o, c.p, c.facts)
                .into_iter()
                .map(|d| d.name)
                // A check of their own, as occ fails without them.
                .filter(|n| n != "extension" && n != "apc.enable_cli")
                .collect();
            if gone.is_empty() {
                c.ok("upd.php_cli", g);
            } else {
                let keys = gone.join(", ");
                c.add("upd.php_cli", g, Severity::Info, Some(keys.clone()), None, Some(Fix::PhpCli), &[("keys", keys)]);
            }
        }
        if c.p.runtime.web_server == WebServer::Apache && !web_conf_in_place(c) {
            c.add("upd.apache_conf", g, Severity::Warning, None, None, Some(Fix::ApacheConf), &[]);
        }
    }
    let expected_command = crate::config::cron::command(c.p, "");
    match &c.o.cron_task {
        None => c.add("upd.cron_task", g, Severity::Critical, None, None, Some(Fix::CronTask), &[]),
        Some(task) if !task.enabled => {
            c.add("upd.cron_task", g, Severity::Critical, Some("disabled".into()), None, Some(Fix::CronTask), &[])
        }
        Some(task) if c.native() && !parts::runs_php(&task.command, &c.p.runtime.php_version) => {
            c.add("upd.cron_php", g, Severity::Warning, Some(task.command.clone()), Some(expected_command), Some(Fix::CronTask), &[]);
        }
        Some(task) if !task.mail_on_error && c.p.cron.mail_on_error => {
            c.add("upd.cron_mail", g, Severity::Info, None, None, Some(Fix::CronTask), &[]);
        }
        Some(_) => c.ok("upd.cron_task", g),
    }
    match c.o.background_mode.as_deref() {
        Some("cron") => c.ok("upd.background_mode", g),
        current => c.add(
            "upd.background_mode",
            g,
            Severity::Warning,
            current.map(str::to_string),
            Some("cron".into()),
            Some(Fix::NextcloudConfig),
            &[],
        ),
    }
    if let (Some(last), true) = (c.o.last_cron, c.o.cron_task.is_some()) {
        let now = crate::now();
        if now > last + 15 * 60 {
            c.add(
                "upd.cron_stale",
                g,
                Severity::Warning,
                Some(last.to_string()),
                None,
                None,
                &[("minutes", ((now - last) / 60).to_string())],
            );
        }
    }
    if c.o.eadir_in_webroot > 0 {
        c.add(
            "upd.eadir",
            g,
            Severity::Warning,
            Some(c.o.eadir_in_webroot.to_string()),
            Some("0".into()),
            Some(Fix::RemoveEaDir),
            &[("count", c.o.eadir_in_webroot.to_string())],
        );
    } else {
        c.ok("upd.eadir", g);
    }
    match c.o.integrity_ok {
        Some(false) => c.add(
            "upd.integrity",
            g,
            Severity::Warning,
            None,
            None,
            if c.o.eadir_in_webroot > 0 { Some(Fix::RemoveEaDir) } else { None },
            &[],
        ),
        Some(true) => c.ok("upd.integrity", g),
        None => {}
    }
    // Nextcloud config that drifted from the profile.
    let wanted = nextcloud::wanted_system(c.p);
    let diffs: Vec<_> = nextcloud::system_differences(&wanted, &c.o.system_config)
        .into_iter()
        .filter(|(k, _, _)| {
            !k.starts_with("redis.") && !k.starts_with("trusted_") && k != "overwriteprotocol" && !k.starts_with("memcache")
        })
        .collect();
    if diffs.is_empty() {
        c.ok("upd.nc_config", g);
    } else {
        let keys: Vec<String> = diffs.iter().map(|(k, _, _)| k.clone()).collect();
        c.add("upd.nc_config", g, Severity::Info, Some(keys.join(", ")), None, Some(Fix::NextcloudConfig), &[("keys", keys.join(", "))]);
    }
}

/// Only the findings, sorted: worst first, then by group.
pub fn findings(rated: &[Rated]) -> Vec<Finding> {
    let mut list: Vec<Finding> = rated.iter().map(|r| r.finding.clone()).collect();
    list.sort_by(|a, b| b.severity.cmp(&a.severity).then(a.group.cmp(&b.group)).then(a.id.cmp(&b.id)));
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;
    use ncm_api::{CronTaskInfo, FpmSettings, PermissionReport, TemplateId};
    use serde_json::json;

    fn facts() -> SystemFacts {
        SystemFacts { memory_mb: 8192, timezone: "Europe/Berlin".into(), ..SystemFacts::default() }
    }

    /// A fresh installation as DSM's defaults leave it.
    fn fresh() -> Observed {
        let mut o = Observed {
            installed: true,
            nextcloud_version: Some("32.0.3".into()),
            webroot: "/volume1/web/nextcloud".into(),
            datadirectory: Some("/volume1/web/nextcloud/data".into()),
            background_mode: Some("ajax".into()),
            open_basedir: Some("/proc/meminfo:/dev/urandom:/tmp/var/services/web:/volume1/web/nextcloud".into()),
            php_extensions_cli: vec!["curl".into(), "gd".into()],
            fpm: Some(FpmSettings {
                mode: "dynamic".into(),
                max_children: 20,
                start_servers: 2,
                min_spare_servers: 1,
                max_spare_servers: 3,
            }),
            permissions: Some(PermissionReport {
                webroot_owner: "http:http".into(),
                webroot_mode: "755".into(),
                config_mode: "644".into(),
                world_readable: 30000,
                hardened: false,
            }),
            eadir_in_webroot: 2,
            ..Observed::default()
        };
        o.system_config.insert("overwrite.cli.url".into(), json!("http://localhost"));
        o.system_config.insert("trusted_domains".into(), json!(["localhost"]));
        o.system_config.insert("memcache.local".into(), json!("\\OC\\Memcache\\APCu"));
        o.php_fpm.insert("memory_limit".into(), "128M".into());
        o.php_fpm.insert("output_buffering".into(), "4096".into());
        o.php_fpm.insert("opcache.memory_consumption".into(), "128".into());
        o.php_fpm.insert("opcache.interned_strings_buffer".into(), "8".into());
        o.php_cli.insert("memory_limit".into(), "128M".into());
        o
    }

    fn ids(rated: &[Rated], severity: Severity) -> Vec<String> {
        rated.iter().filter(|r| r.finding.severity == severity).map(|r| r.finding.id.clone()).collect()
    }

    #[test]
    fn fresh_installation_has_the_known_problems() {
        let mut p = templates::build(TemplateId::Recommended, &facts());
        p.hostname = "cloud.example.com".into();
        let r = check(&fresh(), &p, &facts());
        let crit = ids(&r, Severity::Critical);
        let warn = ids(&r, Severity::Warning);
        assert!(crit.contains(&"upd.cron_task".to_string()), "{crit:?}");
        assert!(crit.contains(&"sec.open_basedir_typo".to_string()));
        assert!(crit.contains(&"sec.config_readable".to_string()));
        assert!(warn.contains(&"perf.php_memory".to_string()));
        assert!(warn.contains(&"perf.output_buffering".to_string()));
        assert!(warn.contains(&"perf.opcache_interned".to_string()));
        assert!(warn.contains(&"sec.https".to_string()));
        assert!(warn.contains(&"sec.trusted_domains".to_string()));
        assert!(warn.contains(&"upd.background_mode".to_string()));
        assert!(warn.contains(&"upd.eadir".to_string()));
        assert!(warn.contains(&"sec.data_in_webroot".to_string()));
        assert!(warn.contains(&"perf.cli_memory".to_string()));
        let all: Vec<_> = r.iter().map(|x| x.finding.title.clone()).collect();
        assert!(all.iter().all(|t| t.starts_with("finding-") && !t.contains('.') && !t.contains('_')));
    }

    #[test]
    fn tuned_installation_is_mostly_fine() {
        let mut p = templates::build(TemplateId::Recommended, &facts());
        p.hostname = "cloud.example.com".into();
        p.paths.data = "/volume1/nextcloud-data".into();
        let mut o = fresh();
        o.datadirectory = Some(p.paths.data.clone());
        o.open_basedir = Some(php::open_basedir(&p, &facts()));
        o.background_mode = Some("cron".into());
        o.system_config.insert("overwriteprotocol".into(), json!("https"));
        o.system_config.insert("trusted_domains".into(), json!(["cloud.example.com"]));
        o.system_config.insert("memcache.locking".into(), json!("\\OC\\Memcache\\Redis"));
        o.system_config.insert("memcache.distributed".into(), json!("\\OC\\Memcache\\Redis"));
        for (k, v) in php::fpm_settings(&p) {
            o.php_fpm.insert(k, v);
        }
        o.php_extensions_cli = vec!["apcu".into(), "redis".into()];
        o.php_cli.insert("memory_limit".into(), "1G".into());
        o.php_cli.insert("apc.enable_cli".into(), "1".into());
        o.fpm = Some(p.php.fpm.clone());
        o.apache_user_conf_managed = true;
        o.sysctl_managed = true;
        o.sysctl = p.kernel.values.clone();
        o.eadir_in_webroot = 0;
        o.permissions = Some(PermissionReport {
            webroot_owner: "root:http".into(),
            webroot_mode: "750".into(),
            config_mode: "640".into(),
            world_readable: 0,
            hardened: true,
        });
        o.cron_task = Some(CronTaskInfo {
            name: "x".into(),
            enabled: true,
            command: crate::config::cron::command(&p, ""),
            interval_minutes: 5,
            mail_on_error: true,
        });
        let r = check(&o, &p, &facts());
        assert!(ids(&r, Severity::Critical).is_empty(), "{:?}", ids(&r, Severity::Critical));
        assert!(ids(&r, Severity::Warning).is_empty(), "{:?}", ids(&r, Severity::Warning));
    }

    #[test]
    fn memory_is_checked_against_the_nas() {
        let p = Profile::default();
        let mut o = fresh();
        let f = SystemFacts { memory_mb: 20480, ..facts() };
        // A single request may take more than the NAS has.
        o.php_fpm.insert("memory_limit".into(), "200G".into());
        assert!(ids(&check(&o, &p, &f), Severity::Warning).contains(&"perf.php_memory_over_ram".to_string()));
        o.php_fpm.insert("memory_limit".into(), "-1".into());
        assert!(ids(&check(&o, &p, &f), Severity::Warning).contains(&"perf.php_memory_over_ram".to_string()));
        o.php_fpm.insert("memory_limit".into(), "2G".into());
        assert!(ids(&check(&o, &p, &f), Severity::Ok).contains(&"perf.php_memory_over_ram".to_string()));
        // Reservations together: OPcache, APCu, workers, database, Redis.
        o.php_fpm.insert("opcache.memory_consumption".into(), "513".into());
        o.php_fpm.insert("apc.shm_size".into(), "513M".into());
        o.fpm = Some(ncm_api::FpmSettings {
            mode: "dynamic".into(),
            max_children: 102,
            start_servers: 20,
            min_spare_servers: 10,
            max_spare_servers: 50,
        });
        assert!(ids(&check(&o, &p, &f), Severity::Ok).contains(&"perf.memory_budget".to_string()));
        o.redis = Some(ncm_api::RedisInfo { maxmemory: Some(12 << 30), ..ncm_api::RedisInfo::default() });
        let r = check(&o, &p, &f);
        let b = r.iter().find(|x| x.finding.id == "perf.memory_budget").unwrap();
        assert_eq!(b.finding.severity, Severity::Warning, "{:?}", b.finding);
        assert!(b.finding.args["parts"].contains("Redis 12G"), "{:?}", b.finding.args);
    }

    #[test]
    fn redis_warns_before_it_is_full_and_against_eviction() {
        let p = Profile::default();
        let mut o = fresh();
        let mb = |n: u64| n << 20;
        let at = |used: u64, policy: &str| ncm_api::RedisInfo {
            used_memory: Some(used),
            maxmemory: Some(mb(100)),
            policy: Some(policy.into()),
            ..ncm_api::RedisInfo::default()
        };
        o.redis = Some(at(mb(50), "noeviction"));
        let r = check(&o, &p, &facts());
        assert!(ids(&r, Severity::Ok).contains(&"perf.redis_memory".to_string()));
        assert!(!r.iter().any(|x| x.finding.id == "perf.redis_eviction"));
        o.redis = Some(at(mb(85), "noeviction"));
        assert!(ids(&check(&o, &p, &facts()), Severity::Warning).contains(&"perf.redis_memory".to_string()));
        o.redis = Some(at(mb(97), "noeviction"));
        assert!(ids(&check(&o, &p, &facts()), Severity::Critical).contains(&"perf.redis_memory".to_string()));
        // An evicting policy may drop file locks.
        o.redis = Some(at(mb(10), "volatile-lru"));
        assert!(ids(&check(&o, &p, &facts()), Severity::Warning).contains(&"perf.redis_eviction".to_string()));
        assert_eq!(p.cache.maxmemory_policy, "noeviction");
    }

    #[test]
    fn missing_cli_extensions_are_critical() {
        let p = templates::build(TemplateId::Recommended, &facts());
        let mut o = fresh();
        o.system_config.insert("memcache.locking".into(), json!("\\OC\\Memcache\\Redis"));
        let r = check(&o, &p, &facts());
        let f = r.iter().find(|x| x.finding.id == "perf.cli_extensions").unwrap();
        assert_eq!(f.finding.severity, Severity::Critical);
        assert_eq!(f.fix, Some(Fix::PhpCli));
    }

    #[test]
    fn dangerous_fixes_need_the_password() {
        let p = templates::build(TemplateId::Recommended, &facts());
        let r = check(&fresh(), &p, &facts());
        let perm = r.iter().find(|x| x.finding.id == "sec.permissions").unwrap();
        assert!(perm.finding.needs_step_up);
        let memory = r.iter().find(|x| x.finding.id == "perf.php_memory").unwrap();
        assert!(memory.finding.needs_step_up);
        let cli = r.iter().find(|x| x.fix == Some(Fix::PhpCli));
        assert!(cli.is_none_or(|c| c.finding.needs_step_up));
    }
}
