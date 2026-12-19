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

use ncm_api::{Profile, RuntimeKind};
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
    "background:ajax",
    "background:webcron",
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
pub fn wanted_system(p: &Profile) -> Vec<(Vec<String>, String, &'static str)> {
    let mut out = all_system(p);
    out.retain(|(k, _, _)| !p.kept.unset(&k[0]));
    out
}

/// What the profile would set, before the values an adoption keeps unset
/// are left out.
pub fn all_system(p: &Profile) -> Vec<(Vec<String>, String, &'static str)> {
    let mut out: Vec<(Vec<String>, String, &'static str)> = Vec::new();
    let mut set = |key: &[&str], value: String, kind: &'static str| {
        out.push((key.iter().map(|s| (*s).to_string()).collect(), value, kind));
    };
    if !p.nextcloud.overwrite_cli_url.is_empty() {
        set(&["overwrite.cli.url"], p.nextcloud.overwrite_cli_url.clone(), "string");
    } else if !p.hostname.is_empty() {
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
    if !p.nextcloud.cache_path.is_empty() {
        set(&["cache_path"], p.nextcloud.cache_path.clone(), "string");
    }
    if !p.nextcloud.log_timezone.is_empty() {
        set(&["logtimezone"], p.nextcloud.log_timezone.clone(), "string");
    }
    for (key, value, kind) in cache_system(p) {
        let refs: Vec<&str> = key.iter().map(String::as_str).collect();
        set(&refs, value, kind);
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

const APCU: &str = "\\OC\\Memcache\\APCu";
const REDIS: &str = "\\OC\\Memcache\\Redis";

/// The cache part of the system config: `redis` first (its keys), then the
/// roles. Without Redis the local cache is APCu and the roles are absent.
pub fn cache_system(p: &Profile) -> Vec<(Vec<String>, String, &'static str)> {
    let mut out = all_cache_system(p);
    out.retain(|(k, _, _)| !p.kept.unset(&k[0]));
    out
}

/// The cache part before the values an adoption keeps unset are left out.
pub fn all_cache_system(p: &Profile) -> Vec<(Vec<String>, String, &'static str)> {
    let mut out: Vec<(Vec<String>, String, &'static str)> = Vec::new();
    let key = |k: &[&str]| k.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
    let redis = super::redis::in_use(p);
    if redis && let Some(t) = super::redis::target(p) {
        out.push((key(&["redis", "host"]), t.host.clone(), "string"));
        out.push((key(&["redis", "port"]), t.port.to_string(), "integer"));
        out.push((key(&["redis", "dbindex"]), p.cache.dbindex.to_string(), "integer"));
        out.push((key(&["redis", "timeout"]), "0.0".into(), "float"));
        out.push((key(&["redis", "read_timeout"]), "0.0".into(), "float"));
        if let Some(name) = t.secret {
            out.push((key(&["redis", "password"]), secret(name), "string"));
        }
    }
    let local = if redis && p.cache.local_in_redis { REDIS } else { APCU };
    out.push((key(&["memcache.local"]), local.into(), "string"));
    if redis && p.cache.distributed {
        out.push((key(&["memcache.distributed"]), REDIS.into(), "string"));
    }
    if redis && p.cache.locking {
        out.push((key(&["memcache.locking"]), REDIS.into(), "string"));
    }
    out
}

/// System config keys the profile does not want: the cache roles that are
/// switched off, `redis` without any Redis role and a password Redis no
/// longer has. Ordered so roles go before the `redis` entry they use.
/// `password_set`: the observation's flag for `redis.password` (it never
/// shows the value, so the key itself is missing there).
pub fn unwanted_system(p: &Profile, current: &BTreeMap<String, serde_json::Value>, password_set: bool) -> Vec<Vec<String>> {
    let wanted = cache_system(p);
    let has = |k: &str| wanted.iter().any(|(key, _, _)| key.join(".") == k);
    let mut out: Vec<Vec<String>> = Vec::new();
    for role in ["memcache.distributed", "memcache.locking"] {
        if current.contains_key(role) && !has(role) {
            out.push(vec![role.to_string()]);
        }
    }
    if let Some(r) = current.get("redis") {
        if !has("redis.host") {
            out.push(vec!["redis".into()]);
        } else if (password_set || r.get("password").is_some()) && !has("redis.password") {
            out.push(vec!["redis".into(), "password".into()]);
        }
    }
    out
}

/// `occ background:<mode>` for the profile's mode.
pub fn background_mode(p: &Profile) -> &'static str {
    match p.nextcloud.background_mode.as_str() {
        "ajax" => "ajax",
        "webcron" => "webcron",
        _ => "cron",
    }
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
    let mut out = all_app(p);
    out.retain(|(app, key, _)| !p.kept.unset(&format!("app:{app}.{key}")));
    out
}

/// App values the profile would set, before the kept ones are left out.
pub fn all_app(p: &Profile) -> Vec<(&'static str, &'static str, String)> {
    let s = &p.nextcloud.sharing;
    let yes_no = |b: bool| if b { "yes".to_string() } else { "no".to_string() };
    let mut out = vec![
        ("core", "backgroundjobs_mode", background_mode(p).to_string()),
        ("core", "shareapi_allow_share_dialog_user_enumeration", yes_no(s.user_enumeration)),
        ("settings", "profile_enabled_by_default", if s.profile_enabled_by_default { "1" } else { "0" }.to_string()),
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
    let mut out = all_retention_system(p);
    out.retain(|(k, _, _)| !p.kept.unset(&k[0]));
    out
}

pub fn all_retention_system(p: &Profile) -> Vec<(Vec<String>, String, &'static str)> {
    vec![
        (vec!["versions_retention_obligation".into()], p.nextcloud.retention.versions.clone(), "string"),
        (vec!["trashbin_retention_obligation".into()], p.nextcloud.retention.trashbin.clone(), "string"),
        (vec!["activity_expire_days".into()], p.nextcloud.retention.activity_expire_days.to_string(), "integer"),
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
pub fn commands(p: &Profile) -> Vec<Occ> {
    let mut out: Vec<Occ> = Vec::new();
    for (key, value, kind) in wanted_system(p).into_iter().chain(retention_system(p)) {
        let refs: Vec<&str> = key.iter().map(String::as_str).collect();
        out.push(Occ::system(&refs, &value, kind));
    }
    for (app, key, value) in wanted_app(p) {
        out.push(Occ::app(app, key, &value));
    }
    out.push(Occ::new([format!("background:{}", background_mode(p)).as_str()]));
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
        let cmds = commands(&p);
        assert!(cmds.iter().all(|c| ALLOWED_COMMANDS.contains(&c.args[0].as_str())));
        let urls: Vec<_> = cmds.iter().filter(|c| c.args.get(1).map(String::as_str) == Some("overwrite.cli.url")).collect();
        assert_eq!(urls[0].args[2], "--value=https://cloud.example.com");
        assert!(cmds.iter().any(|c| c.args == ["config:system:set", "memcache.locking", "--value=\\OC\\Memcache\\Redis", "--type=string"]));
        assert!(cmds.iter().any(|c| c.args.contains(&"--value=@@NCM_SECRET:redis_password@@".to_string())));
    }

    #[test]
    fn differences() {
        let p = Profile { hostname: "cloud.example.com".into(), ..Profile::default() };
        let wanted = wanted_system(&p);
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

    fn redis_cfg() -> BTreeMap<String, serde_json::Value> {
        let mut c = BTreeMap::new();
        c.insert("memcache.local".to_string(), serde_json::json!(APCU));
        c.insert("memcache.distributed".to_string(), serde_json::json!(REDIS));
        c.insert("memcache.locking".to_string(), serde_json::json!(REDIS));
        c.insert("redis".to_string(), serde_json::json!({"host": "/s/redis/redis.sock", "port": 0, "password": "***"}));
        c
    }

    #[test]
    fn roles_switch_independently() {
        let mut p = Profile::default();
        p.cache.distributed = false;
        let keys: Vec<String> = cache_system(&p).iter().map(|(k, _, _)| k.join(".")).collect();
        assert!(keys.contains(&"memcache.locking".to_string()) && !keys.contains(&"memcache.distributed".to_string()));
        assert_eq!(unwanted_system(&p, &redis_cfg(), true), vec![vec!["memcache.distributed".to_string()]]);
        p.cache.local_in_redis = true;
        assert!(cache_system(&p).iter().any(|(k, v, _)| k[0] == "memcache.local" && v == REDIS));
    }

    #[test]
    fn without_redis_everything_redis_goes() {
        let mut p = Profile::default();
        p.cache.kind = ncm_api::CacheKind::ApcuOnly;
        p.php.sessions_in_redis = false;
        let wanted = cache_system(&p);
        assert_eq!(wanted.len(), 1);
        assert_eq!(wanted[0].1, APCU);
        let gone = unwanted_system(&p, &redis_cfg(), true);
        // Roles first, then the redis entry they used.
        assert_eq!(gone, vec![vec!["memcache.distributed".to_string()], vec!["memcache.locking".to_string()], vec!["redis".to_string()]]);
    }

    #[test]
    fn external_redis_without_password_drops_the_old_one() {
        let mut p = Profile::default();
        p.cache.kind = ncm_api::CacheKind::RedisExternal;
        p.cache.external = ncm_api::RedisEndpoint { host: "cache.example.com".into(), port: 6379, socket: String::new(), password: false };
        assert!(unwanted_system(&p, &redis_cfg(), true).contains(&vec!["redis".to_string(), "password".to_string()]));
        assert!(cache_system(&p).iter().any(|(k, v, _)| k.join(".") == "redis.host" && v == "cache.example.com"));
    }

    #[test]
    fn background_modes() {
        let mut p = Profile::default();
        assert_eq!(background_mode(&p), "cron");
        p.nextcloud.background_mode = "webcron".into();
        assert_eq!(background_mode(&p), "webcron");
        assert!(commands(&p).iter().any(|c| c.args == ["background:webcron"]));
        p.nextcloud.background_mode = "evil".into();
        assert_eq!(background_mode(&p), "cron");
    }

    #[test]
    fn a_hidden_password_is_still_removed() {
        // The observation never shows secrets: the key is missing, the flag says it is set.
        let mut p = Profile::default();
        p.cache.kind = ncm_api::CacheKind::RedisExternal;
        p.cache.external = ncm_api::RedisEndpoint { host: "127.0.0.1".into(), port: 6379, socket: String::new(), password: false };
        let mut current = redis_cfg();
        current.insert("redis".into(), serde_json::json!({"host": "127.0.0.1", "port": 6379}));
        assert!(unwanted_system(&p, &current, true).contains(&vec!["redis".to_string(), "password".to_string()]));
        assert!(!unwanted_system(&p, &current, false).iter().any(|k| k.len() == 2));
    }
}
