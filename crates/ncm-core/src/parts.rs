//! Parts outside Nextcloud that an adoption leaves as found: PHP's command
//! line, the web server, the kernel values and the DSM task.
//!
//! A part is compared with what really is in effect, whoever wrote it: the
//! user's own line in `/etc/sysctl.conf` counts as much as the manager's
//! block. Only what is missing or different is worth a recommendation; a
//! part that already has everything is no subject at all.

use std::collections::BTreeMap;

use ncm_api::{CacheKind, Difference, Observed, Profile, RuntimeKind, SystemFacts, WebServer};

use crate::config::{nextcloud, php, sysctl};
use crate::units::parse_size;

fn difference(name: &str, current: Option<String>, wanted: impl Into<String>) -> Difference {
    Difference { name: name.into(), current, wanted: wanted.into(), source: None }
}

fn on(v: &str) -> bool {
    matches!(v.to_ascii_lowercase().as_str(), "1" | "on" | "yes" | "true")
}

/// What the part or list behind a `kept.*` setting still lacks; `None` for
/// every other setting.
pub fn differences(key: &str, o: &Observed, target: &Profile, recommended: &Profile, facts: &SystemFacts) -> Option<Vec<Difference>> {
    match key {
        "kept.leave_php_cli" => Some(php_cli(o, target, facts)),
        "kept.leave_web_conf" => Some(web_conf(o, target)),
        "kept.leave_sysctl" => Some(kernel(o, &recommended.kernel.values)),
        "kept.leave_cron" => Some(cron(o, target, recommended.cron.mail_on_error)),
        "kept.php_ini" => Some(php_values(o, target)),
        "kept.nextcloud_unset" => Some(nextcloud_values(o, target)),
        _ => None,
    }
}

/// PHP of `occ` and `cron.php`. Its memory limit is a setting of its own.
pub fn php_cli(o: &Observed, p: &Profile, facts: &SystemFacts) -> Vec<Difference> {
    let mut out = Vec::new();
    let uses = |class: &str| {
        ["memcache.local", "memcache.distributed", "memcache.locking"]
            .iter()
            .any(|k| o.system_config.get(*k).and_then(serde_json::Value::as_str).is_some_and(|v| v.contains(class)))
    };
    let apcu = uses("APCu");
    if !o.php_extensions_cli.is_empty() {
        let missing: Vec<&str> = [("apcu", apcu), ("redis", uses("Redis"))]
            .iter()
            .filter(|(e, used)| *used && !o.php_extensions_cli.iter().any(|x| x == e))
            .map(|(e, _)| *e)
            .collect();
        if !missing.is_empty() {
            out.push(difference("extension", None, missing.join(", ")));
        }
    }
    let flag = |key: &str, wanted: bool| {
        // PHP answers `false` for a setting of an extension that is not loaded.
        let now = o.php_cli.get(key).filter(|v| *v != "false")?;
        (wanted && !on(now)).then(|| difference(key, Some("0".into()), "1"))
    };
    let apcu_on = apcu && p.php.apcu_enable_cli;
    // Without the module PHP does not know its settings: the files tell
    // whether loading it is enough.
    let unknown = o.php_cli.get("apc.enable_cli").is_some_and(|v| v == "false");
    let in_files = crate::config::cli_ini::effective(o.php_cli_files.as_deref().unwrap_or_default(), "apc.enable_cli");
    if apcu_on && unknown && !in_files.is_some_and(|(v, _)| on(v)) {
        out.push(difference("apc.enable_cli", in_files.map(|_| "0".into()), "1"));
    } else {
        out.extend(flag("apc.enable_cli", apcu_on));
    }
    out.extend(flag("opcache.enable_cli", p.php.opcache_enable_cli));
    if let Some(now) = o.php_cli.get("date.timezone")
        && !p.php.timezone.is_empty()
        && !crate::tz::same(if now.is_empty() { "UTC" } else { now }, &p.php.timezone, facts)
    {
        out.push(difference("date.timezone", Some(now.clone()).filter(|v| !v.is_empty()), p.php.timezone.clone()));
    }
    // Where the value in effect comes from.
    let files = o.php_cli_files.as_deref().unwrap_or_default();
    for d in &mut out {
        d.source = crate::config::cli_ini::effective(files, &d.name).map(|(_, file)| file.to_string());
    }
    out
}

/// The command line settings that belong to the settings `keys`, for a plan
/// that changes these only.
pub fn php_cli_keys(keys: &[&str], o: &Observed, p: &Profile, facts: &SystemFacts) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in keys {
        match *key {
            "php.cli_memory_limit" => out.push("memory_limit".into()),
            "php.timezone" => out.push("date.timezone".into()),
            "kept.leave_php_cli" => out.extend(php_cli(o, p, facts).into_iter().map(|d| d.name)),
            k if k.starts_with("cache.") => out.push("extension".into()),
            _ => {}
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Values of secrets stay hidden.
fn shown(value: &str) -> String {
    if value.contains(crate::config::SECRET_PREFIX) { "***".into() } else { value.to_string() }
}

fn same_value(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim().trim_matches('"'), b.trim().trim_matches('"'));
    a == b || (parse_size(a).is_some() && parse_size(a) == parse_size(b)) || (on(a) && on(b))
}

/// PHP values an adoption kept although the manager would write others,
/// compared with what PHP uses now (its own defaults included).
pub fn php_values(o: &Observed, target: &Profile) -> Vec<Difference> {
    let mut clean = target.clone();
    clean.kept.php_ini.clear();
    php::fpm_settings(&clean)
        .into_iter()
        .filter(|(k, _)| target.kept.php_ini.contains_key(k))
        .filter_map(|(k, wanted)| {
            let now = o.php_fpm.get(&k).cloned().or_else(|| (k == "opcache.save_comments").then(|| "1".into()));
            let same =
                now.as_deref().is_some_and(|n| same_value(n, &wanted) || (k == "session.save_path" && php::same_session_path(n, &wanted)));
            (!same).then(|| difference(&k, now.filter(|v| !v.is_empty()), shown(&wanted)))
        })
        .collect()
}

/// What Nextcloud does when a value is not set, for the values the manager
/// sets: writing the same down changes nothing.
pub fn nextcloud_default(key: &str) -> Option<&'static str> {
    Some(match key {
        "versions_retention_obligation" | "trashbin_retention_obligation" => "auto",
        "loglevel" => "2",
        "log_rotate_size" => "104857600",
        "logtimezone" => "UTC",
        "app:core.shareapi_allow_share_dialog_user_enumeration" => "yes",
        "app:core.shareapi_default_expire_date" => "no",
        "app:settings.profile_enabled_by_default" => "1",
        "activity_expire_days" => "365",
        "app:core.backgroundjobs_mode" => "ajax",
        _ => return None,
    })
}

/// Nextcloud values an adoption kept unset and that would change something;
/// those with a setting of their own are offered there.
pub fn nextcloud_values(o: &Observed, target: &Profile) -> Vec<Difference> {
    let mut clean = target.clone();
    clean.kept.nextcloud_unset.clear();
    let mut all: Vec<(String, String, bool)> = Vec::new();
    for (key, value, _) in nextcloud::all_system(&clean).into_iter().chain(nextcloud::all_retention_system(&clean)) {
        // Caches and the address of Redis belong to the Redis settings.
        if key[0] != "redis" && !key[0].starts_with("memcache.") {
            all.push((key[0].clone(), value, o.system_config.contains_key(&key[0])));
        }
    }
    for (app, key, value) in nextcloud::all_app(&clean) {
        all.push((format!("app:{app}.{key}"), value, o.app_config.contains_key(&format!("{app}.{key}"))));
    }
    let mut out: Vec<Difference> = Vec::new();
    for (key, value, set) in all {
        if set || crate::settings::is_own_setting(&key) || !target.kept.unset(&key) || nextcloud_default(&key) == Some(value.as_str()) {
            continue;
        }
        match out.iter_mut().find(|d| d.name == key) {
            // Lists such as trusted proxies: one entry with all values.
            Some(d) => d.wanted = format!("{}, {}", d.wanted, shown(&value)),
            None => out.push(difference(&key, None, shown(&value))),
        }
    }
    out
}

/// Whether a larger number than the wanted one is just as good: queue
/// lengths, buffers and watch limits, but not switches.
fn larger_is_fine(key: &str) -> bool {
    !matches!(key, "vm.overcommit_memory" | "vm.swappiness")
}

fn kernel_fits(key: &str, now: &str, wanted: &str) -> bool {
    now == wanted || (larger_is_fine(key) && now.parse::<u64>().ok().zip(wanted.parse::<u64>().ok()).is_some_and(|(n, w)| n >= w))
}

/// Kernel values that are not in effect, or that `/etc/sysctl.conf` sets
/// otherwise and therefore loses at the next start.
pub fn kernel(o: &Observed, wanted: &BTreeMap<String, String>) -> Vec<Difference> {
    wanted
        .iter()
        .filter(|(k, _)| sysctl::ALLOWED.contains(&k.as_str()))
        .filter_map(|(k, w)| {
            let live = o.sysctl.get(k);
            let file = o.sysctl_file.get(k);
            let bad = |v: &&String| !kernel_fits(k, v, w);
            let current = match (live, file) {
                (None, None) => None,
                _ => Some(live.filter(bad).or_else(|| file.filter(bad))?.clone()),
            };
            Some(difference(k, current, w.clone()))
        })
        .collect()
}

/// The manager's block for `/etc/sysctl.conf`: the values that are not in
/// effect and the ones its block holds already. Lines of the user's own
/// that do the same are not repeated.
pub fn kernel_block(o: &Observed, wanted: &BTreeMap<String, String>, block: &str) -> String {
    let held = sysctl::parse(block);
    let lacking = kernel(o, wanted);
    let values = wanted
        .iter()
        .filter(|(k, _)| held.contains_key(*k) || lacking.iter().any(|d| d.name == **k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    sysctl::block(&values)
}

/// Whether a task's command runs the PHP version of the installation,
/// written with or without its folder.
pub fn runs_php(command: &str, version: &str) -> bool {
    let binary = php::php_binary(version);
    let name = binary.rsplit('/').next().unwrap_or_default();
    command.split(|c: char| c.is_whitespace() || "\"';&|".contains(c)).any(|w| w.rsplit('/').next() == Some(name))
}

/// The DSM task for background jobs. How often it runs is a setting of its own.
pub fn cron(o: &Observed, p: &Profile, mail: bool) -> Vec<Difference> {
    let mut out = Vec::new();
    if nextcloud::background_mode(p) != "cron" {
        return out;
    }
    let Some(task) = &o.cron_task else { return vec![difference("cron-task", None, "true")] };
    if !task.enabled {
        out.push(difference("cron-task", Some("false".into()), "true"));
    }
    if p.runtime.kind == RuntimeKind::Native && !runs_php(&task.command, &p.runtime.php_version) {
        out.push(difference("cron-command", Some(task.command.clone()), php::php_binary(&p.runtime.php_version)));
    }
    if mail && !task.mail_on_error {
        out.push(difference("cron-mail", Some("false".into()), "true"));
    }
    out
}

/// What the web server's own settings file lacks.
pub fn web_conf(o: &Observed, p: &Profile) -> Vec<Difference> {
    let mut out = Vec::new();
    let conf = &o.web_conf;
    // `default` is what applies without a line: nothing to add when that is enough.
    let mut at_least = |name: &str, default: u32, wanted: u32| {
        let now = conf.get(name);
        if now.map_or(Some(default), |v| v.parse::<u32>().ok()).is_none_or(|n| n < wanted) {
            out.push(difference(name, now.cloned(), wanted.to_string()));
        }
    };
    match p.runtime.web_server {
        WebServer::Apache => {
            // Synology's 150 with 32 threads each makes 128.
            at_least("MaxRequestWorkers", 128, p.web.max_request_workers.clamp(32, 512));
            at_least("TimeOut", 60, p.web.timeout_seconds);
            if !conf.contains_key("ServerName") {
                out.push(difference("ServerName", None, "localhost"));
            }
            // Synology does not load the module: only a limit someone set counts.
            if conf.get("RequestReadTimeout").is_some_and(|v| v.contains("body=") && !v.split([' ', ',']).any(|x| x == "body=0")) {
                out.push(difference("RequestReadTimeout", conf.get("RequestReadTimeout").cloned(), "body=0"));
            }
            if p.web.favicon_redirects && !conf.contains_key("favicon") {
                out.push(difference("web-favicon", None, "true"));
            }
        }
        WebServer::Nginx => {
            at_least("fastcgi_read_timeout", 60, p.web.timeout_seconds);
            let wanted = parse_size(&p.php.upload_max_filesize).unwrap_or_default();
            let now = conf.get("client_max_body_size");
            // 0 means no limit.
            if now.is_none_or(|v| v != "0" && parse_size(v).is_none_or(|n| n < wanted)) {
                out.push(difference("client_max_body_size", now.cloned(), p.php.upload_max_filesize.clone()));
            }
            if !conf.contains_key("protected") {
                out.push(difference("web-protected", None, "true"));
            }
        }
    }
    out
}

/// The settings the comparison needs from Apache's or nginx's own file. Only names
/// and numbers: nothing else of the file leaves the root helper.
pub fn read_web_conf(text: &str) -> BTreeMap<String, String> {
    const NAMES: &[&str] =
        &["MaxRequestWorkers", "TimeOut", "ServerName", "RequestReadTimeout", "fastcgi_read_timeout", "client_max_body_size"];
    let mut out = BTreeMap::new();
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        if let Some((word, value)) = line.split_once(char::is_whitespace) {
            // Apache's old name for the same value.
            let word = if word.eq_ignore_ascii_case("MaxClients") { "MaxRequestWorkers" } else { word };
            if let Some(name) = NAMES.iter().find(|n| n.eq_ignore_ascii_case(word)) {
                let value = value.trim().trim_end_matches(';').trim();
                let value = match *name {
                    "fastcgi_read_timeout" => seconds(value),
                    // Only that it is set matters, not the name itself.
                    "ServerName" => "true".into(),
                    _ => value.chars().take(80).collect(),
                };
                out.insert((*name).to_string(), value);
            }
        }
        if line.contains("theming/favicon") {
            out.insert("favicon".into(), "true".into());
        }
        // Nextcloud's private folders are closed.
        if line.contains("3rdparty") && (line.contains("404") || line.contains("deny")) {
            out.insert("protected".into(), "true".into());
        }
    }
    out
}

/// An nginx time in seconds.
fn seconds(v: &str) -> String {
    let (number, unit) = v.split_at(v.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len());
    let factor = match unit {
        "" | "s" => 1,
        "m" => 60,
        "h" => 3600,
        _ => return v.chars().take(80).collect(),
    };
    number.parse::<u64>().map_or_else(|_| v.chars().take(80).collect(), |n| (n * factor).to_string())
}

/// Hands a part to the manager when a setting that lives in it changes:
/// the user asked for exactly that value, and as long as the part is left
/// alone nothing would happen. `pending` are the keys to bring about.
pub fn unlock(p: &mut Profile, pending: &[&str]) {
    let any = |keys: &[&str]| pending.iter().any(|k| keys.contains(k));
    if any(&["php.cli_memory_limit"]) {
        p.kept.leave_php_cli = false;
    }
    if any(&["cron.interval_minutes"]) {
        p.kept.leave_cron = false;
    }
    let redis = matches!(p.cache.kind, CacheKind::RedisContainer | CacheKind::RedisPackage);
    if pending.iter().any(|k| k.starts_with("database.")) || (redis && any(&["cache.maxmemory", "cache.maxmemory_policy"])) {
        p.kept.leave_containers = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncm_api::CronTaskInfo;
    use serde_json::json;

    const OWN: &str = "kernel.panic=3\nnet.core.somaxconn = 65535\nnet.core.netdev_max_backlog=2000\n\
                       net.ipv4.tcp_max_syn_backlog=2048\nvm.overcommit_memory = 1\nnet.ipv4.tcp_tw_reuse  = 1\n";

    fn facts() -> SystemFacts {
        SystemFacts { timezone: "Europe/Berlin".into(), ..SystemFacts::default() }
    }

    fn names(d: &[Difference]) -> Vec<&str> {
        d.iter().map(|d| d.name.as_str()).collect()
    }

    #[test]
    fn kernel_values_of_the_users_own_count() {
        let wanted = Profile::default().kernel.values;
        let mut o = Observed { sysctl: wanted.clone(), sysctl_file: sysctl::parse(OWN), ..Observed::default() };
        assert!(kernel(&o, &wanted).is_empty());
        assert_eq!(kernel_block(&o, &wanted, ""), "");
        // Larger queues are as good; a switch is not.
        o.sysctl.insert("net.core.netdev_max_backlog".into(), "5000".into());
        assert!(kernel(&o, &wanted).is_empty());
        o.sysctl.insert("vm.overcommit_memory".into(), "2".into());
        assert_eq!(names(&kernel(&o, &wanted)), ["vm.overcommit_memory"]);
        // Only what is missing is written.
        assert_eq!(kernel_block(&o, &wanted, ""), "vm.overcommit_memory = 1\n");
        // In effect now, but the file says otherwise: lost at the next start.
        o.sysctl = wanted.clone();
        o.sysctl_file.insert("net.core.somaxconn".into(), "128".into());
        let d = kernel(&o, &wanted);
        assert_eq!((names(&d), d[0].current.as_deref()), (vec!["net.core.somaxconn"], Some("128")));
        // What the manager's block holds stays in it.
        assert_eq!(kernel_block(&o, &wanted, "vm.overcommit_memory = 1").lines().count(), 2);
    }

    #[test]
    fn a_task_with_the_right_php_is_enough() {
        let p = Profile::default();
        let task = |command: &str| CronTaskInfo {
            name: "My cron".into(),
            enabled: true,
            command: command.into(),
            interval_minutes: 5,
            mail_on_error: true,
        };
        let mut o = Observed { cron_task: Some(task("sudo -u http php84 -f /volume1/web/nc/cron.php")), ..Observed::default() };
        assert!(cron(&o, &p, true).is_empty());
        o.cron_task = Some(task("/usr/local/bin/php84 -f /volume1/web/nc/cron.php"));
        assert!(cron(&o, &p, true).is_empty());
        o.cron_task = Some(task("/usr/local/bin/php83 -f /volume1/web/php84/cron.php"));
        assert_eq!(names(&cron(&o, &p, true)), ["cron-command"]);
        let mut off = task("php84 -f /volume1/web/nc/cron.php");
        off.enabled = false;
        off.mail_on_error = false;
        o.cron_task = Some(off);
        assert_eq!(names(&cron(&o, &p, true)), ["cron-task", "cron-mail"]);
        assert_eq!(names(&cron(&o, &p, false)), ["cron-task"]);
        o.cron_task = None;
        assert_eq!(names(&cron(&o, &p, true)), ["cron-task"]);
    }

    #[test]
    fn command_line_php_compares_what_is_loaded() {
        let mut p = Profile::default();
        p.php.timezone = "Europe/Berlin".into();
        let mut o = Observed { php_extensions_cli: vec!["apcu".into(), "redis".into()], ..Observed::default() };
        o.system_config.insert("memcache.local".into(), json!("\\OC\\Memcache\\APCu"));
        o.system_config.insert("memcache.locking".into(), json!("\\OC\\Memcache\\Redis"));
        for (k, v) in [("apc.enable_cli", "1"), ("opcache.enable_cli", "On"), ("date.timezone", "Europe/Berlin")] {
            o.php_cli.insert(k.into(), v.into());
        }
        assert!(php_cli(&o, &p, &facts()).is_empty());
        // APCu not loaded: switching it on belongs to it.
        o.php_extensions_cli.retain(|e| e != "apcu");
        o.php_cli.insert("apc.enable_cli".into(), "false".into());
        assert_eq!(names(&php_cli(&o, &p, &facts())), ["extension", "apc.enable_cli"]);
        o.php_extensions_cli.push("apcu".into());
        o.php_cli.insert("apc.enable_cli".into(), "1".into());
        // Not loaded on the command line: no setting to change.
        o.php_cli.insert("opcache.enable_cli".into(), "false".into());
        assert!(php_cli(&o, &p, &facts()).is_empty());
        o.php_extensions_cli.retain(|e| e != "redis");
        o.php_cli.insert("apc.enable_cli".into(), "0".into());
        o.php_cli.insert("date.timezone".into(), String::new());
        let d = php_cli(&o, &p, &facts());
        assert_eq!(names(&d), ["extension", "apc.enable_cli", "date.timezone"]);
        assert_eq!(d[0].wanted, "redis");
    }

    #[test]
    fn values_that_change_nothing_are_not_listed() {
        let mut p = Profile::default();
        p.kept.nextcloud_unset = ["trashbin_retention_obligation", "log_rotate_size", "maintenance_window_start", "activity_expire_days"]
            .map(String::from)
            .to_vec();
        let o = Observed::default();
        // The maintenance window has a setting of its own.
        let d = nextcloud_values(&o, &p);
        assert_eq!(names(&d), ["activity_expire_days"]);
        assert_eq!((d[0].current.as_deref(), d[0].wanted.as_str()), (None, "90"));
        // PHP: kept once, but in effect as the manager would set it.
        p.kept.php_ini.insert("opcache.revalidate_freq".into(), "60".into());
        p.kept.php_ini.insert("opcache.max_accelerated_files".into(), String::new());
        p.kept.php_ini.insert("opcache.save_comments".into(), String::new());
        let mut o = Observed::default();
        o.php_fpm.insert("opcache.revalidate_freq".into(), "60".into());
        o.php_fpm.insert("opcache.max_accelerated_files".into(), "10000".into());
        assert_eq!(names(&php_values(&o, &p)), ["opcache.max_accelerated_files"]);
        o.php_fpm.insert("opcache.max_accelerated_files".into(), "20000".into());
        assert!(php_values(&o, &p).is_empty());
    }

    #[test]
    fn own_web_server_lines_count() {
        let mut p = Profile::default();
        // The manager's own files have everything the comparison asks for.
        let mut o = Observed { web_conf: read_web_conf(&crate::config::apache::user_conf_block(&p)), ..Observed::default() };
        assert!(web_conf(&o, &p).is_empty(), "{:?}", web_conf(&o, &p));
        o.web_conf = read_web_conf("# TimeOut 9999\nMaxClients 256\nTimeout 60\nServerName nas.example.com\nRequestReadTimeout body=20\n");
        assert_eq!(names(&web_conf(&o, &p)), ["TimeOut", "RequestReadTimeout", "web-favicon"]);
        assert_eq!(o.web_conf["ServerName"], "true");
        // What Synology sets itself is enough where it is enough.
        o.web_conf.clear();
        assert_eq!(names(&web_conf(&o, &p)), ["TimeOut", "ServerName", "web-favicon"]);
        p.runtime.web_server = WebServer::Nginx;
        o.web_conf = read_web_conf(&crate::config::nginx::native_user_conf(&p, "/run/php-fpm/php-x.sock"));
        assert!(web_conf(&o, &p).is_empty(), "{:?}", web_conf(&o, &p));
        o.web_conf = read_web_conf("client_max_body_size 0;\nfastcgi_read_timeout 2h;\n");
        assert_eq!(names(&web_conf(&o, &p)), ["web-protected"]);
    }

    #[test]
    fn changing_a_value_hands_over_its_part_only() {
        let mut p = Profile::default();
        p.kept.leave_php_cli = true;
        p.kept.leave_cron = true;
        p.kept.leave_containers = true;
        unlock(&mut p, &["php.memory_limit"]);
        assert!(p.kept.leave_php_cli && p.kept.leave_cron && p.kept.leave_containers);
        unlock(&mut p, &["database.buffer_pool_size"]);
        assert!(p.kept.leave_php_cli && p.kept.leave_cron && !p.kept.leave_containers);
        unlock(&mut p, &["cron.interval_minutes", "php.cli_memory_limit"]);
        assert!(!p.kept.leave_php_cli && !p.kept.leave_cron);
    }
}
