//! What to do about a finding the manager does not change itself: because
//! the user runs that part (a database or Redis of their own), or because
//! only they can decide. Every open finding has a fix or a guide.

use ncm_api::{DatabaseKind, Finding, Guide, Observed, Profile, RuntimeKind, Severity, Snippet};

use crate::config::php;

fn guide(name: &str) -> Guide {
    Guide { text: format!("guide-{name}"), ..Guide::default() }
}

trait With {
    fn lines(self, title: &str, text: impl Into<String>) -> Self;
    fn at(self, page: &str) -> Self;
    fn arg(self, key: &str, value: impl Into<String>) -> Self;
}

impl With for Guide {
    fn lines(mut self, title: &str, text: impl Into<String>) -> Self {
        self.snippets.push(Snippet { title: format!("guide-{title}"), text: text.into() });
        self
    }
    fn at(mut self, page: &str) -> Self {
        self.page = Some(page.into());
        self
    }
    fn arg(mut self, key: &str, value: impl Into<String>) -> Self {
        self.args.insert(key.into(), value.into());
        self
    }
}

/// A word for the shell, quoted only when it has to be.
fn word(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "/._-:=".contains(c)) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// The `occ` command line for a person signed in by SSH.
fn occ(p: &Profile, container: &str, args: &str) -> String {
    match p.runtime.kind {
        RuntimeKind::Native => format!(
            "sudo -u http {} {} {args}",
            php::php_binary(&p.runtime.php_version),
            word(&format!("{}/occ", p.paths.webroot.trim_end_matches('/')))
        ),
        RuntimeKind::Docker => format!("sudo docker exec -u www-data {} php occ {args}", word(container)),
    }
}

/// Lines for the `[mysqld]` section that bring one database setting about.
fn database_lines(key: &str, value: &str) -> Option<String> {
    Some(match key {
        "database.buffer_pool_size" => format!("innodb_buffer_pool_size = {value}"),
        "database.max_connections" => format!("max_connections = {value}"),
        "database.max_allowed_packet" => format!("max_allowed_packet = {value}"),
        "database.transaction_isolation" => format!("transaction_isolation = {value}"),
        "database.tmp_table_size" => format!("tmp_table_size = {value}\nmax_heap_table_size = {value}"),
        "database.binlog" if value == "true" => "log_bin = mysql-bin\nbinlog_format = ROW".into(),
        "database.binlog" => "skip_log_bin = 1".into(),
        "database.binlog_expire_days" => {
            format!("binlog_expire_logs_seconds = {}", value.parse::<u64>().ok().filter(|d| *d > 0).unwrap_or(7) * 86400)
        }
        "database.slow_log" if value == "true" => "slow_query_log = 1\nlog_queries_not_using_indexes = 0".into(),
        "database.slow_log" => "slow_query_log = 0\nlog_queries_not_using_indexes = 0".into(),
        _ => return None,
    })
}

fn own_database(lines: impl Into<String>) -> Guide {
    guide("database-own").lines("in-mysqld", lines)
}

/// Whether the manager runs the database. The kind alone does not tell: a
/// container of the user's own has the same one.
fn managed(o: &Observed, p: &Profile) -> bool {
    o.own_database.is_none() && matches!(p.database.kind, DatabaseKind::MariadbContainer | DatabaseKind::Mariadb10Package)
}

/// How a person signed in by SSH starts the database again.
fn restart_database(o: &Observed, p: &Profile) -> String {
    if p.database.kind == DatabaseKind::Mariadb10Package {
        return "sudo synopkg restart MariaDB10".into();
    }
    let own = o.own_database.as_ref().map(|d| d.container.clone()).filter(|c| !c.is_empty());
    let container = own.unwrap_or_else(|| {
        let project = p.paths.project.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        if managed(o, p) && !project.is_empty() { format!("{project}-mariadb") } else { "<container>".into() }
    });
    format!("sudo docker restart {}", if container.starts_with('<') { container } else { word(&container) })
}

/// The guide for a setting of a database the user runs.
pub fn for_setting(key: &str, recommended: &str) -> Option<Guide> {
    database_lines(key, recommended).map(own_database)
}

/// Gives every open finding without a fix its guide.
pub fn add(findings: &mut [Finding], o: &Observed, p: &Profile, container: &str) {
    for f in findings {
        f.guide = (f.severity != Severity::Ok && !f.fixable).then(|| for_finding(f, o, p, container));
    }
}

fn for_finding(f: &Finding, o: &Observed, p: &Profile, container: &str) -> Guide {
    let occ = |args: &str| occ(p, container, args);
    let arg = |key: &str| f.args.get(key).cloned().unwrap_or_default();
    let database = |key: &str, value: &str| own_database(database_lines(key, value).unwrap_or_default());
    match f.id.as_str() {
        "nc.not_installed" => guide("not-installed").at("install"),
        "perf.redis_unlimited" | "perf.redis_memory" | "perf.redis_eviction" => {
            // A limit only helps when it is above what is there now.
            let now = o.redis.as_ref().and_then(|r| r.maxmemory).unwrap_or(0) >> 20;
            let wanted = crate::units::parse_redis_size(&p.cache.maxmemory).unwrap_or(0) >> 20;
            let mb = if f.id == "perf.redis_memory" { wanted.max(now * 2) } else { wanted.max(now) }.max(256);
            guide("redis-own")
                .lines("in-redis-conf", format!("maxmemory {mb}mb\nmaxmemory-policy noeviction"))
                .lines("in-compose", format!("--maxmemory {mb}mb --maxmemory-policy noeviction"))
        }
        "sec.redis_password" => guide("redis-password")
            .lines("in-redis-conf", "requirepass <password>")
            .lines("command", occ("config:system:set redis password --value='<password>'")),
        "db.transaction_isolation" => database("database.transaction_isolation", "READ-COMMITTED"),
        "db.buffer_pool" => database("database.buffer_pool_size", f.wanted.as_deref().unwrap_or("256M")),
        "db.charset" => own_database("character_set_server = utf8mb4\ncollation_server = utf8mb4_general_ci"),
        "db.binlog_forever" => database("database.binlog_expire_days", &p.database.binlog_expire_days.to_string()),
        // The manager's own database is not set up that way: switched on by
        // hand, it is gone after a restart.
        "db.slow_log_noise" if managed(o, p) => guide("slow-counter").lines("command", restart_database(o, p)),
        "db.slow_log_noise" => own_database("log_queries_not_using_indexes = 0"),
        "db.slow_counter" => guide("slow-counter").lines("command", restart_database(o, p)),
        "db.slow_queries" => guide("slow-queries").at("instance_settings"),
        "db.unreachable" => guide("db-unreachable"),
        "upd.database_image" | "upd.cache_image" => guide("service-image")
            .lines("in-compose-image", format!("image: {}", arg("image")))
            .lines("command", format!("sudo docker pull {}", word(&arg("image")))),
        "db.version" => guide("database-version").arg("minimum", arg("minimum")),
        "db.mariadb10_package" => guide("database-package"),
        "perf.memory_budget" => guide("memory-budget").at("instance_settings"),
        "perf.opcache_full" | "perf.interned_full" | "perf.apcu_full" => guide("php-memory-full").at("instance_settings"),
        "perf.fpm_workers" => guide("fpm-workers"),
        "sec.data_in_webroot" => {
            let folder = o.datadirectory.as_deref().and_then(|d| d.strip_prefix(o.webroot.trim_end_matches('/'))).unwrap_or("/data");
            let host = if p.hostname.is_empty() { "cloud.example.com" } else { &p.hostname };
            guide("data-in-webroot").lines("test", format!("curl -I {}", word(&format!("https://{host}{folder}/.ocdata"))))
        }
        "sec.trusted_proxies" => guide("trusted-proxies").lines(
            "command",
            format!("{}\n{}", occ("config:system:delete trusted_proxies"), occ("config:system:set trusted_proxies 0 --value='<address>'")),
        ),
        "sec.setup_check" => {
            let detail = o.setup_checks.iter().find(|c| c.name == arg("name")).map(|c| c.description.clone()).unwrap_or_default();
            guide("setup-check").arg("detail", detail).lines("command", occ("setupchecks"))
        }
        "logs.harmless" => guide("logs-harmless"),
        "logs.fpm_socket" => guide("logs-fpm"),
        "logs.errors" => {
            let look = |file: &str| format!("sudo tail -n 50 {file}");
            match arg("source").as_str() {
                "nginx" => guide("logs-errors-nginx").lines("command", look("/var/log/nginx/error.log")),
                "apache" => guide("logs-errors-web").lines("command", look("/var/packages/WebStation/var/log/apache24_error_log")),
                "php-fpm" => {
                    let version = p.runtime.php_version.replace('.', "");
                    guide("logs-errors-web").lines("command", look(&format!("/var/log/php{version}-fpm.log")))
                }
                _ => guide("logs-errors"),
            }
        }
        "upd.cron_stale" => {
            let command = o.cron_task.as_ref().map(|t| t.command.trim().to_string()).unwrap_or_default();
            let command = match p.runtime.kind {
                RuntimeKind::Native if !command.starts_with("sudo") => format!("sudo -u http {command}"),
                RuntimeKind::Docker if !command.starts_with("sudo") => format!("sudo {command}"),
                _ => command,
            };
            guide("cron-stale").lines("command", command)
        }
        "upd.db_upgrade" => guide("database-upgrade").at("update").lines("command", occ("upgrade")),
        "upd.integrity" => guide("integrity").lines("command", occ("integrity:check-core")),
        "upd.redis_extension_list" => guide("extension-list"),
        _ => guide("default").at("instance_settings"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncm_api::Group;
    use std::collections::BTreeMap;

    fn finding(id: &str) -> Finding {
        Finding {
            id: id.into(),
            group: Group::Performance,
            severity: Severity::Warning,
            title: String::new(),
            args: BTreeMap::new(),
            current: None,
            wanted: None,
            fixable: false,
            needs_step_up: false,
            own_choice: false,
            settings: Vec::new(),
            guide: None,
            own_service: None,
        }
    }

    #[test]
    fn open_findings_without_a_fix_get_a_guide() {
        let mut p = Profile::default();
        p.cache.maxmemory = "513mb".into();
        let mut list = vec![finding("perf.redis_unlimited"), finding("db.binlog_forever"), finding("made.up"), finding("sec.https")];
        list[3].fixable = true;
        add(&mut list, &Observed::default(), &p, "");
        let redis = list[0].guide.as_ref().unwrap();
        assert_eq!(redis.snippets[0].text, "maxmemory 513mb\nmaxmemory-policy noeviction");
        assert!(list[1].guide.as_ref().unwrap().snippets[0].text.contains("binlog_expire_logs_seconds = 604800"));
        assert!(list[2].guide.is_some() && list[3].guide.is_none());
    }

    #[test]
    fn commands_are_safe_to_copy() {
        let mut p = Profile::default();
        assert_eq!(occ(&p, "", "setupchecks"), "sudo -u http /usr/local/bin/php84 /volume1/web/nextcloud/occ setupchecks");
        p.paths.webroot = "/volume1/web/my cloud's".into();
        assert!(occ(&p, "", "x").contains("'/volume1/web/my cloud'\\''s/occ' x"));
        p.runtime.kind = RuntimeKind::Docker;
        assert_eq!(occ(&p, "nc-app", "x"), "sudo docker exec -u www-data nc-app php occ x");
    }
}
