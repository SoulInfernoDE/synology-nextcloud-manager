//! Nextcloud settings as `occ` commands.
//!
//! `config.php` is never edited as text (typographic quotes copied from blogs
//! break it silently); every value is set with `occ config:system:set` and a
//! type, every app value with `occ config:app:set`.
//!
//! Secrets stay placeholders in these commands (plans show them so). The
//! helper never puts a filled-in secret on a command line, where every
//! account can read it: a `config:system:set` with a placeholder (only the
//! pairs in [`crate::protocol::OCC_SECRETS`]) becomes `occ config:import`
//! with the value as JSON on standard input.

use std::collections::BTreeMap;

use ncm_api::{CacheKind, Profile, RuntimeKind};
use serde::{Deserialize, Serialize};

use super::{secret, secret as names};

/// One `occ` call. Arguments are passed as a list, never through a shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Occ {
    pub args: Vec<String>,
}

impl Occ {
    pub fn new<I: IntoIterator<Item = S>, S: Into<String>>(args: I) -> Self {
        Self { args: args.into_iter().map(Into::into).collect() }
    }

    fn system(key: &[&str], value: &str, kind: &str) -> Self {
        let mut args = vec!["config:system:set".to_string()];
        args.extend(key.iter().map(|k| (*k).to_string()));
        args.push(format!("--value={value}"));
        args.push(format!("--type={kind}"));
        Self { args }
    }

    fn app(app: &str, key: &str, value: &str) -> Self {
        Self::new(["config:app:set", app, key, &format!("--value={value}")])
    }

    /// Display form, e.g. for plans.
    pub fn display(&self) -> String {
        format!("occ {}", self.args.join(" "))
    }
}

/// Commands that are allowed at all (first argument), checked by the helper.
pub const ALLOWED_COMMANDS: &[&str] = &[
    "status",
    "config:system:set",
    "config:system:get",
    "config:system:delete",
    "config:app:set",
    "config:app:get",
    "config:app:delete",
    "config:list",
    "app:list",
    "app:enable",
    "app:disable",
    "app:install",
    "app:update",
    "background:cron",
    "maintenance:mode",
    "maintenance:repair",
    "maintenance:update:htaccess",
    "maintenance:install",
    "maintenance:mimetype:update-db",
    "maintenance:mimetype:update-js",
    "db:add-missing-indices",
    "db:add-missing-columns",
    "db:add-missing-primary-keys",
    "db:convert-filecache-bigint",
    "db:info",
    "db:schema:check",
    "db:size",
    "setupchecks",
    "integrity:check-core",
    "upgrade",
    "theming:config",
    "log:manage",
    "files:scan",
    "user:info",
    "update:check",
    "check",
];

/// The system config a profile wants, as (key path, value, type).
pub fn wanted_system(p: &Profile, redis_socket: Option<&str>) -> Vec<(Vec<String>, String, &'static str)> {
    let mut out: Vec<(Vec<String>, String, &'static str)> = Vec::new();
    let mut set = |key: &[&str], value: String, kind: &'static str| {
        out.push((key.iter().map(|s| (*s).to_string()).collect(), value, kind));
    };
    if !p.hostname.is_empty() {
        set(&["overwrite.cli.url"], format!("https://{}", p.hostname), "string");
    }
    if !p.nextcloud.overwrite_protocol.is_empty() {
        set(&["overwriteprotocol"], p.nextcloud.overwrite_protocol.clone(), "string");
    }
    let domains = trusted_domains(p);
    for (i, d) in domains.iter().enumerate() {
        set(&["trusted_domains", &i.to_string()], d.clone(), "string");
    }
    for (i, d) in p.nextcloud.trusted_proxies.iter().enumerate() {
        set(&["trusted_proxies", &i.to_string()], d.clone(), "string");
    }
    if p.runtime.kind == RuntimeKind::Native {
        set(&["htaccess.RewriteBase"], "/".into(), "string");
    }
    if !p.nextcloud.default_phone_region.is_empty() {
        set(&["default_phone_region"], p.nextcloud.default_phone_region.clone(), "string");
    }
    if !p.nextcloud.default_language.is_empty() {
        set(&["default_language"], p.nextcloud.default_language.clone(), "string");
    }
    if !p.nextcloud.default_locale.is_empty() {
        set(&["default_locale"], p.nextcloud.default_locale.clone(), "string");
    }
    set(&["maintenance_window_start"], p.nextcloud.maintenance_window_start.to_string(), "integer");
    set(&["loglevel"], p.nextcloud.loglevel.to_string(), "integer");
    set(&["log_rotate_size"], p.nextcloud.log_rotate_size.to_string(), "integer");
    if !p.paths.log_file.is_empty() {
        set(&["logfile"], p.paths.log_file.clone(), "string");
    }
    if !p.paths.temp.is_empty() {
        set(&["tempdirectory"], p.paths.temp.clone(), "string");
    }
    set(&["memcache.local"], "\\OC\\Memcache\\APCu".into(), "string");
    if p.cache.kind != CacheKind::ApcuOnly {
        set(&["memcache.distributed"], "\\OC\\Memcache\\Redis".into(), "string");
        set(&["memcache.locking"], "\\OC\\Memcache\\Redis".into(), "string");
        let redis = super::redis::nextcloud_redis_config(p, redis_socket);
        set(&["redis", "host"], redis["host"].as_str().unwrap_or_default().to_string(), "string");
        set(&["redis", "port"], redis["port"].to_string(), "integer");
        set(&["redis", "dbindex"], "0".into(), "integer");
        set(&["redis", "timeout"], "0.0".into(), "float");
        set(&["redis", "read_timeout"], "0.0".into(), "float");
        set(&["redis", "password"], secret(names::REDIS), "string");
    }
    if let Some(mail) = &p.nextcloud.mail
        && !mail.host.is_empty()
    {
        set(&["mail_smtpmode"], "smtp".into(), "string");
        set(&["mail_smtphost"], mail.host.clone(), "string");
        set(&["mail_smtpport"], mail.port.to_string(), "integer");
        set(&["mail_smtpsecure"], mail.secure.clone(), "string");
        set(&["mail_smtpauth"], if mail.auth { "true" } else { "false" }.into(), "boolean");
        set(&["mail_from_address"], mail.from_address.clone(), "string");
        set(&["mail_domain"], mail.domain.clone(), "string");
        if mail.auth {
            set(&["mail_smtpname"], mail.user.clone(), "string");
            set(&["mail_smtppassword"], secret(names::SMTP), "string");
        }
    }
    for (k, v) in &p.expert.system_config {
        let (value, kind) = match v {
            serde_json::Value::Bool(b) => (b.to_string(), "boolean"),
            serde_json::Value::Number(n) if n.is_i64() => (n.to_string(), "integer"),
            serde_json::Value::Number(n) => (n.to_string(), "float"),
            serde_json::Value::String(s) => (s.clone(), "string"),
            _ => continue,
        };
        set(&[k.as_str()], value, kind);
    }
    out
}

pub fn trusted_domains(p: &Profile) -> Vec<String> {
    let mut domains = p.nextcloud.trusted_domains.clone();
    if !p.hostname.is_empty() && !domains.contains(&p.hostname) {
        domains.insert(0, p.hostname.clone());
    }
    domains
}

/// App config a profile wants, as (app, key, value).
pub fn wanted_app(p: &Profile) -> Vec<(&'static str, &'static str, String)> {
    let s = &p.nextcloud.sharing;
    let yes_no = |b: bool| if b { "yes".to_string() } else { "no".to_string() };
    let mut out = vec![
        ("core", "backgroundjobs_mode", "cron".to_string()),
        ("core", "shareapi_allow_share_dialog_user_enumeration", yes_no(s.user_enumeration)),
        ("settings", "profile_enabled_by_default", if s.profile_enabled_by_default { "1" } else { "0" }.to_string()),
        ("activity", "activity_expire_days", p.nextcloud.retention.activity_expire_days.to_string()),
    ];
    if s.default_expire_days > 0 {
        out.push(("core", "shareapi_default_expire_date", "yes".into()));
        out.push(("core", "shareapi_expire_after_n_days", s.default_expire_days.to_string()));
    } else {
        out.push(("core", "shareapi_default_expire_date", "no".into()));
    }
    if !s.default_quota.is_empty() {
        out.push(("files", "default_quota", s.default_quota.clone()));
    }
    out
}

/// System config set by the retention settings.
pub fn retention_system(p: &Profile) -> Vec<(Vec<String>, String, &'static str)> {
    vec![
        (vec!["versions_retention_obligation".into()], p.nextcloud.retention.versions.clone(), "string"),
        (vec!["trashbin_retention_obligation".into()], p.nextcloud.retention.trashbin.clone(), "string"),
    ]
}

/// App bundles.
pub fn bundle_apps(bundle: &str) -> &'static [&'static str] {
    match bundle {
        "groupware" => &["calendar", "contacts", "tasks", "notes"],
        "security" => &["suspicious_login", "twofactor_totp", "twofactor_nextcloud_notification"],
        "media" => &["music", "files_3dmodelviewer"],
        _ => &[],
    }
}

/// All commands to bring Nextcloud to the profile.
pub fn commands(p: &Profile, redis_socket: Option<&str>) -> Vec<Occ> {
    let mut out: Vec<Occ> = Vec::new();
    for (key, value, kind) in wanted_system(p, redis_socket).into_iter().chain(retention_system(p)) {
        let refs: Vec<&str> = key.iter().map(String::as_str).collect();
        out.push(Occ::system(&refs, &value, kind));
    }
    for (app, key, value) in wanted_app(p) {
        out.push(Occ::app(app, key, &value));
    }
    out.push(Occ::new(["background:cron"]));
    for bundle in &p.nextcloud.app_bundles {
        for app in bundle_apps(bundle) {
            out.push(Occ::new(["app:install", app]));
        }
    }
    if p.runtime.kind == RuntimeKind::Native {
        out.push(Occ::new(["maintenance:update:htaccess"]));
    }
    out
}

/// Compares the wanted system config with what `occ config:list system` gave.
/// Returns the keys that differ (wanted, current).
pub fn system_differences(
    wanted: &[(Vec<String>, String, &'static str)],
    current: &BTreeMap<String, serde_json::Value>,
) -> Vec<(String, String, Option<String>)> {
    let mut out = Vec::new();
    for (key, value, _) in wanted {
        let mut node: Option<&serde_json::Value> = current.get(&key[0]);
        for part in &key[1..] {
            node = node.and_then(|n| match n {
                serde_json::Value::Object(m) => m.get(part),
                serde_json::Value::Array(a) => part.parse::<usize>().ok().and_then(|i| a.get(i)),
                _ => None,
            });
        }
        let current_text = node.map(|n| match n {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        });
        let joined = key.join(".");
        if value.contains(super::SECRET_PREFIX) {
            // Secrets: only "set or not" can be compared.
            if current_text.is_none() {
                out.push((joined, "***".into(), None));
            }
            continue;
        }
        let same = current_text.as_deref().is_some_and(|c| c == value || numeric_equal(c, value));
        if !same {
            out.push((joined, value.clone(), current_text));
        }
    }
    out
}

fn numeric_equal(a: &str, b: &str) -> bool {
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() < f64::EPSILON,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_lists() {
        let p = Profile { hostname: "cloud.example.com".into(), ..Profile::default() };
        let cmds = commands(&p, Some("/s/redis/redis.sock"));
        assert!(cmds.iter().all(|c| ALLOWED_COMMANDS.contains(&c.args[0].as_str())));
        let urls: Vec<_> = cmds.iter().filter(|c| c.args.get(1).map(String::as_str) == Some("overwrite.cli.url")).collect();
        assert_eq!(urls[0].args[2], "--value=https://cloud.example.com");
        assert!(cmds.iter().any(|c| c.args == ["config:system:set", "memcache.locking", "--value=\\OC\\Memcache\\Redis", "--type=string"]));
        assert!(cmds.iter().any(|c| c.args.contains(&"--value=@@NCM_SECRET:redis_password@@".to_string())));
    }

    #[test]
    fn differences() {
        let p = Profile { hostname: "cloud.example.com".into(), ..Profile::default() };
        let wanted = wanted_system(&p, Some("/s/redis.sock"));
        let mut current = BTreeMap::new();
        current.insert("overwrite.cli.url".to_string(), serde_json::json!("http://localhost"));
        current.insert("trusted_domains".to_string(), serde_json::json!(["cloud.example.com"]));
        current.insert("loglevel".to_string(), serde_json::json!(2));
        let d = system_differences(&wanted, &current);
        assert!(d.iter().any(|(k, _, c)| k == "overwrite.cli.url" && c.as_deref() == Some("http://localhost")));
        assert!(!d.iter().any(|(k, _, _)| k == "trusted_domains.0"));
        assert!(!d.iter().any(|(k, _, _)| k == "loglevel"));
        assert!(d.iter().any(|(k, v, _)| k == "redis.password" && v == "***"));
    }
}
