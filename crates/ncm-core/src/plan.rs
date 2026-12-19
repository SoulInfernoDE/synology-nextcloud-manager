//! Plans: the changes that fix findings or bring the system to the profile.
//!
//! A plan is computed completely before anything happens: each step has a
//! diff for the user and the helper request that makes the change. The
//! agent backs up every target before the first step and can restore it.

use std::collections::BTreeMap;

use ncm_api::{CacheKind, Change, DatabaseKind, Observed, Profile, RuntimeKind, SystemFacts, WebServer};
use serde::{Deserialize, Serialize};

use crate::config::{self, apache, cli_ini, compose, extension_list, mariadb, nextcloud, nginx, php, redis, sysctl};
use crate::parts;
use crate::protocol::{BlockFile, ComposeAction, CronSpec, InstanceRef, ManagedFile, PermissionMode, Request, WebStation};
use crate::rules::Fix;

/// What the agent knows about the surroundings of an installation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Surroundings {
    /// UUID of the Web Station PHP profile.
    pub php_profile_uuid: Option<String>,
    /// PHP backend id of Web Station for the profile's PHP version.
    pub php_backend: Option<u32>,
    pub service_id: Option<String>,
    pub portal_id: Option<String>,
    /// Name of the cron task.
    pub cron_name: String,
    /// App container (Docker).
    pub container: String,
    /// Current content of the files the plan may change (secrets masked).
    pub files: BTreeMap<String, String>,
    /// Current Web Station profile as JSON (secrets masked).
    pub php_profile: Option<serde_json::Value>,
    /// The database and cache project belongs to the manager (it carries
    /// the manager's marker); other projects are never changed.
    #[serde(default)]
    pub project_managed: bool,
    /// The SynoCommunity Redis package is installed.
    #[serde(default)]
    pub redis_package: bool,
    /// The installation's Redis runs in a container of the user's own
    /// project, which the manager never changes.
    #[serde(default)]
    pub redis_foreign: bool,
    /// Roots of other Web Station services that use the same PHP profile.
    #[serde(default)]
    pub profile_shared_with: Vec<String>,
    /// A single improvement: only these values change.
    #[serde(default)]
    pub limit: Option<crate::settings::Limit>,
    /// The only settings of PHP's command line to change; `extension`
    /// stands for the extensions. `None`: all of them.
    #[serde(default)]
    pub cli: Option<Vec<String>>,
}

/// The Web Station profile as it is now: as stored when the observation
/// has it, otherwise rebuilt from the observed values (observations of
/// versions before 0.4.3).
pub fn current_php_profile(o: &Observed, p: &Profile) -> serde_json::Value {
    if let Some(v) = &o.web_profile {
        return v.clone();
    }
    let wanted = php::fpm_settings(p);
    let redis_sessions = o.php_fpm.get("session.save_handler").is_some_and(|h| h == "redis");
    // A value of the settings page the profile does not set, as far as it
    // is more than PHP's default (sessions in files, empty values).
    let page_value = |key: &str, value: &str| {
        php::SETTINGS_PAGE_KEYS.contains(&key)
            && !value.is_empty()
            && (redis_sessions || !(key.starts_with("session.") || key.starts_with("redis.session.")))
    };
    let settings: serde_json::Map<String, serde_json::Value> = o
        .php_fpm
        .iter()
        .filter(|(k, v)| wanted.contains_key(*k) || page_value(k, v))
        .map(|(k, v)| (k.clone(), serde_json::json!(v)))
        .collect();
    serde_json::json!({
        "profile_name": o.web_service.as_ref().and_then(|w| w.php_profile.clone()).unwrap_or_default(),
        "open_basedir": o.open_basedir.clone().unwrap_or_default(),
        "fpm_settings": o.fpm.clone(),
        "extensions": o.php_extensions_fpm.iter().filter(|e| *e != "apcu" && php::profile_extension(e)).collect::<Vec<_>>(),
        "php_settings": settings,
    })
}

/// One step of a plan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub change: Change,
    pub request: Request,
}

/// Key of a file in [`Surroundings::files`].
pub fn file_key(file: &ManagedFile) -> String {
    serde_json::to_string(file).unwrap_or_default()
}

pub fn block_key(file: BlockFile) -> String {
    format!("block:{}", serde_json::to_string(&file).unwrap_or_default())
}

/// A unified diff, secrets masked.
pub fn diff(before: &str, after: &str, name: &str) -> String {
    let d = similar::TextDiff::from_lines(before, after);
    d.unified_diff()
        .context_radius(3)
        .header(&format!("a/{}", name.trim_start_matches('/')), &format!("b/{}", name.trim_start_matches('/')))
        .to_string()
}

struct Builder<'a> {
    p: &'a Profile,
    o: &'a Observed,
    facts: &'a SystemFacts,
    instance: &'a InstanceRef,
    s: &'a Surroundings,
    plan_id: &'a str,
    steps: Vec<Step>,
    warnings: Vec<String>,
}

impl Builder<'_> {
    fn push(&mut self, title: &str, target: &str, diff: String, request: Request) {
        let id = format!("{}-{}", self.plan_id, self.steps.len() + 1);
        self.steps.push(Step {
            change: Change { id, title: title.into(), args: BTreeMap::new(), target: target.into(), diff, values: Vec::new() },
            request,
        });
    }

    fn write_file(&mut self, title: &str, file: ManagedFile, target: &str, content: String) {
        let before = self.s.files.get(&file_key(&file)).cloned().unwrap_or_default();
        if before == content {
            return;
        }
        let d = diff(&before, &content, target);
        self.push(title, target, d, Request::WriteFile { file, content, backup: self.plan_id.to_string() });
    }

    fn write_block(&mut self, title: &str, file: BlockFile, target: &str, body: String) {
        let before = self.s.files.get(&block_key(file)).cloned().unwrap_or_default();
        if before.trim_end() == body.trim_end() {
            return;
        }
        let d = diff(&before, &body, target);
        self.push(title, target, d, Request::WriteBlock { file, body, backup: self.plan_id.to_string() });
    }

    fn occ(&mut self, title: &str, args: Vec<String>) {
        let shown = nextcloud::Occ { args: args.clone() }.display();
        self.push(title, "occ", format!("+ {shown}\n"), Request::Occ { instance: self.instance.clone(), args });
    }
}

/// The steps for a set of fixes. `fixes` are applied in a fixed order so
/// a plan always does the same thing in the same order.
pub fn build(
    fixes: &[Fix],
    p: &Profile,
    o: &Observed,
    facts: &SystemFacts,
    instance: &InstanceRef,
    s: &Surroundings,
    plan_id: &str,
) -> (Vec<Step>, Vec<String>) {
    let mut fixes: Vec<Fix> = fixes.to_vec();
    // Nextcloud's cache settings need APCu and Redis on the command line
    // first, or every later occ call fails.
    if fixes.contains(&Fix::NextcloudConfig) && p.runtime.kind == RuntimeKind::Native {
        fixes.push(Fix::PhpCli);
    }
    // The whole PHP profile includes the settings of the page.
    if fixes.contains(&Fix::PhpProfile) {
        fixes.retain(|f| *f != Fix::SettingsPhp);
    }
    fixes.sort();
    fixes.dedup();
    let mut b = Builder { p, o, facts, instance, s, plan_id, steps: Vec::new(), warnings: Vec::new() };
    let native = p.runtime.kind == RuntimeKind::Native;
    // A Redis switch: start and check the new Redis first, then config.php,
    // then PHP (in the loop), then check again.
    let switch = fixes.contains(&Fix::RedisSwitch);
    if switch {
        redis_source(&mut b);
        if b.warnings.iter().any(|w| w.starts_with("plan-redis-")) {
            return (Vec::new(), b.warnings);
        }
        redis_check(&mut b, "change-redis-check");
    }
    if switch || fixes.contains(&Fix::NextcloudConfig) {
        cache_config(&mut b);
    }
    for fix in fixes {
        match fix {
            Fix::PhpProfile if native => php_profile(&mut b),
            Fix::PhpCli if native && !p.kept.leave_php_cli => {
                let file = ManagedFile::PhpCliIni { php: p.runtime.php_version.clone() };
                let own = s.files.get(&file_key(&file)).cloned().unwrap_or_default();
                let plan = cli_ini::plan(p, o, facts, &own, s.cli.as_deref());
                let target = format!("{}/{}", php::cli_ini_dir(&p.runtime.php_version), php::CLI_INI_NAME);
                let before = b.steps.len();
                b.write_file("change-php-cli", file, &target, plan.content);
                if let Some(step) = b.steps.get_mut(before) {
                    step.change.values = plan.changes;
                }
                if plan.overridden {
                    b.warnings.push("plan-php-cli-overridden".into());
                }
            }
            Fix::ApacheConf if native && !p.kept.leave_web_conf => {
                b.write_block("change-apache-conf", BlockFile::ApacheUserConf, apache::USER_CONF, apache::user_conf_block(p));
            }
            Fix::NginxConf if native && !p.kept.leave_web_conf => nginx_conf(&mut b),
            Fix::Sysctl if !p.kept.leave_sysctl => {
                let before = b.steps.len();
                // Only what is not in effect: lines of the user's own stay
                // as they are and are not repeated.
                let held = s.files.get(&block_key(BlockFile::Sysctl)).cloned().unwrap_or_default();
                b.write_block("change-sysctl", BlockFile::Sysctl, sysctl::FILE, parts::kernel_block(o, &p.kernel.values, &held));
                if b.steps.len() > before || !parts::kernel(o, &p.kernel.values).is_empty() {
                    b.push("change-sysctl-apply", "sysctl", String::new(), Request::SysctlApply);
                }
            }
            Fix::NextcloudConfig => nc_config(&mut b),
            Fix::CronTask if p.kept.leave_cron => {}
            Fix::CronTask if nextcloud::background_mode(p) != "cron" => {
                if let Some(t) = &o.cron_task
                    && config::cron::is_manager_task(&t.name)
                {
                    b.push(
                        "change-cron-disable",
                        &format!("dsm-task:{}", t.name),
                        format!("- {} ({} min)\n", t.command, t.interval_minutes),
                        Request::CronDisable { name: t.name.clone() },
                    );
                }
            }
            Fix::CronTask => {
                let spec = CronSpec {
                    name: s.cron_name.clone(),
                    user: config::cron::user(p).into(),
                    command: config::cron::command(p, &s.container),
                    interval_minutes: p.cron.interval_minutes,
                    mail_on_error: p.cron.mail_on_error,
                };
                let before = o
                    .cron_task
                    .as_ref()
                    .map(|t| format!("{} ({} min, {})\n", t.command, t.interval_minutes, if t.enabled { "on" } else { "off" }))
                    .unwrap_or_default();
                let after = format!("{} ({} min, on)\n", spec.command, spec.interval_minutes);
                if before == after {
                    continue;
                }
                b.push("change-cron-task", &format!("dsm-task:{}", spec.name), diff(&before, &after, "task"), Request::CronTask { spec });
            }
            // Parts left as found.
            Fix::PhpCli | Fix::ApacheConf | Fix::NginxConf if native => {}
            Fix::Sysctl => {}
            Fix::Permissions if native => {
                b.push(
                    "change-permissions",
                    &p.paths.webroot,
                    "root:http 750/640, apps config themes updater: http\n".into(),
                    Request::Permissions { instance: instance.clone(), mode: PermissionMode::Hardened },
                );
            }
            Fix::RemoveEaDir => {
                b.push(
                    "change-eadir",
                    &o.webroot,
                    format!("- {} @eaDir\n", o.eadir_in_webroot),
                    Request::RemoveEaDir { instance: instance.clone() },
                );
            }
            Fix::DbIndices => {
                for cmd in ["db:add-missing-indices", "db:add-missing-columns", "db:add-missing-primary-keys"] {
                    b.occ("change-db-indices", vec![cmd.into()]);
                }
            }
            Fix::DbConfig => db_config(&mut b),
            Fix::RedisConfig => redis_config(&mut b),
            Fix::WebService if p.web.hsts && o.portal.as_ref().is_some_and(|x| !x.hsts) => {
                if let Some(portal) = &s.portal_id {
                    b.push(
                        "change-portal-hsts",
                        &format!("portal:{portal}"),
                        "+ hsts\n".into(),
                        Request::WebStation { call: WebStation::PortalHsts { portal: portal.clone(), hsts: true }, backup: plan_id.into() },
                    );
                }
            }
            Fix::FpmRedis if native => {
                if o.redis_in_extension_list == Some(false) {
                    list_redis(&mut b);
                }
                fpm_redis(&mut b);
            }
            Fix::FpmRedis => {}
            Fix::ExtensionList if native && o.redis_in_extension_list == Some(false) => {
                list_redis(&mut b);
            }
            Fix::ExtensionList => {}
            Fix::MaintenanceOff => b.occ("change-maintenance-off", vec!["maintenance:mode".into(), "--off".into()]),
            Fix::RedisSwitch => {}
            Fix::SettingsPhp if native => php_values(&mut b),
            Fix::SettingsNextcloud => settings_config(&mut b),
            _ => b.warnings.push("plan-fix-not-for-runtime".into()),
        }
    }
    // Only the first check and nothing to change: nothing to do.
    if switch && b.steps.iter().all(|s| s.change.title == "change-redis-check") {
        b.steps.clear();
    }
    if switch && !b.steps.is_empty() && config::redis::in_use(p) {
        redis_check(&mut b, "change-redis-verify");
    }
    (b.steps, b.warnings)
}

/// Starts the Redis the profile names, before anything uses it.
fn redis_source(b: &mut Builder<'_>) {
    let p = b.p;
    if !config::redis::in_use(p) {
        return;
    }
    let native = p.runtime.kind == RuntimeKind::Native;
    match p.cache.kind {
        CacheKind::RedisContainer if !native => {
            // The Docker variant keeps the Redis of its own project.
            if !b.s.project_managed {
                b.warnings.push("plan-redis-not-managed".into());
            }
        }
        CacheKind::RedisContainer => {
            let own = !p.cache.project.is_empty();
            if !own && !b.s.project_managed {
                b.warnings.push("plan-redis-project-needed".into());
                return;
            }
            let project = config::redis::container_project(p);
            // Nextcloud already uses this Redis: only changed files, then a restart.
            let current = b.o.system_config.get("redis").and_then(|r| r.get("host")).and_then(|h| h.as_str());
            let same = config::redis::target(p).is_some_and(|t| current == Some(t.host.as_str()));
            if same && b.p.kept.leave_containers {
                return;
            }
            if same {
                let before = b.steps.len();
                let file = |p: &Profile| if own { compose::redis_project_services(p) } else { compose::native_services(p) };
                b.write_file(
                    "change-compose",
                    ManagedFile::Compose { project: project.clone() },
                    &format!("{project}/compose.yaml"),
                    file(p),
                );
                b.write_file(
                    "change-redis-config",
                    ManagedFile::RedisConf { project: project.clone() },
                    &format!("{project}/conf/redis.conf"),
                    redis::redis_conf(p, Some("/run/redis")),
                );
                if b.steps.len() > before {
                    b.push(
                        "change-redis-restart",
                        &project.clone(),
                        "restart redis\n".into(),
                        Request::Compose { project, action: ComposeAction::Restart },
                    );
                }
                return;
            }
            b.push(
                "change-secret-redis",
                "secret:redis_password",
                "+ password (random, if there is none)\n".into(),
                Request::EnsureSecret { name: config::secret::REDIS.into() },
            );
            if own {
                // The compose file first: it marks the new folder as the manager's.
                b.write_file(
                    "change-compose",
                    ManagedFile::Compose { project: project.clone() },
                    &format!("{project}/compose.yaml"),
                    compose::redis_project_services(p),
                );
                for (path, uid, mode) in [
                    (project.clone(), 0, 0o755),
                    (format!("{project}/sockets"), 0, 0o755),
                    (config::redis::socket_dir(p), compose::REDIS_UID, 0o755),
                ] {
                    b.push(
                        "change-folder",
                        &path,
                        format!("+ {path}\n"),
                        Request::EnsureFolder { path: path.clone(), uid, gid: uid, mode },
                    );
                }
                b.write_file(
                    "change-compose-env",
                    ManagedFile::ComposeEnv { project: project.clone() },
                    &format!("{project}/.env"),
                    compose::redis_env_file(),
                );
            } else {
                b.push(
                    "change-folder",
                    &config::redis::socket_dir(p),
                    format!("+ {}\n", config::redis::socket_dir(p)),
                    Request::EnsureFolder {
                        path: config::redis::socket_dir(p),
                        uid: compose::REDIS_UID,
                        gid: compose::REDIS_UID,
                        mode: 0o755,
                    },
                );
                b.write_file(
                    "change-compose",
                    ManagedFile::Compose { project: project.clone() },
                    &format!("{project}/compose.yaml"),
                    compose::native_services(p),
                );
                b.write_file(
                    "change-compose-env",
                    ManagedFile::ComposeEnv { project: project.clone() },
                    &format!("{project}/.env"),
                    compose::env_file(p),
                );
            }
            b.write_file(
                "change-redis-config",
                ManagedFile::RedisConf { project: project.clone() },
                &format!("{project}/conf/redis.conf"),
                redis::redis_conf(p, Some("/run/redis")),
            );
            b.push("change-redis-start", &project.clone(), "up redis\n".into(), Request::Compose { project, action: ComposeAction::Up });
        }
        CacheKind::RedisPackage => {
            if !native {
                b.warnings.push("plan-redis-package-native-only".into());
                return;
            }
            if !b.s.redis_package {
                b.warnings.push("plan-redis-package-missing".into());
                return;
            }
            // Nextcloud already uses the package as it is set up.
            let current = b.o.system_config.get("redis").and_then(|r| r.get("host")).and_then(|h| h.as_str());
            if p.kept.leave_containers && current == Some(redis::PACKAGE_SOCKET) {
                return;
            }
            b.push(
                "change-secret-redis",
                "secret:redis_password",
                "+ password (random, if there is none)\n".into(),
                Request::EnsureSecret { name: config::secret::REDIS.into() },
            );
            let before = b.s.files.get(&block_key(BlockFile::RedisPackageConf)).cloned().unwrap_or_default();
            let body = redis::package_block(p);
            if before.trim_end() != body.trim_end() {
                b.write_block("change-redis-package", BlockFile::RedisPackageConf, redis::PACKAGE_CONF, body);
                b.push(
                    "change-redis-package-restart",
                    "package:redis",
                    "restart redis\n".into(),
                    Request::PackageRestart { package: "redis".into() },
                );
            }
        }
        CacheKind::RedisExternal | CacheKind::ApcuOnly => {}
    }
}

/// Connects to Redis the way Nextcloud will.
fn redis_check(b: &mut Builder<'_>, title: &str) {
    let Some(t) = config::redis::target(b.p) else { return };
    let shown = if t.is_socket() { t.host.clone() } else { format!("{}:{}", t.host, t.port) };
    b.push(
        title,
        &format!("redis:{shown}"),
        format!("PING {shown} (database {})\n", b.p.cache.dbindex),
        Request::RedisCheck {
            instance: b.instance.clone(),
            host: t.host,
            port: t.port,
            secret: t.secret.map(str::to_string),
            dbindex: b.p.cache.dbindex,
        },
    );
}

/// Cache keys of config.php: set what differs (`redis` before the roles),
/// then remove roles and the `redis` entry that are no longer wanted.
fn cache_config(b: &mut Builder<'_>) {
    let wanted = nextcloud::cache_system(b.p);
    let differences = nextcloud::system_differences(&wanted, &b.o.system_config);
    // A new Redis gets its password even if the old one had one set; the
    // observation shows secrets only as "set", never in the config.
    let moved = differences.iter().any(|(k, _, _)| k == "redis.host" || k == "redis.port");
    let password_set = b.o.secrets.get("redis.password").copied().unwrap_or(false);
    for (key, value, kind) in &wanted {
        let joined = key.join(".");
        let differs = differences.iter().any(|(k, _, _)| *k == joined) && !(joined == "redis.password" && password_set);
        if differs || (moved && joined == "redis.password") {
            let mut args = vec!["config:system:set".to_string()];
            args.extend(key.iter().cloned());
            args.push(format!("--value={value}"));
            args.push(format!("--type={kind}"));
            b.occ("change-nc-cache", args);
        }
    }
    for key in nextcloud::unwanted_system(b.p, &b.o.system_config, password_set) {
        let mut args = vec!["config:system:delete".to_string()];
        args.extend(key);
        b.occ("change-nc-cache", args);
    }
}

/// A Web Station profile as it compares: Web Station stores some values
/// with quotes and PHP reports them without; output_buffering = off is
/// reported as empty or 0.
fn comparable(v: &serde_json::Value) -> serde_json::Value {
    let mut v = v.clone();
    if let Some(m) = v.get_mut("php_settings").and_then(serde_json::Value::as_object_mut) {
        for x in m.values_mut() {
            if let Some(s) = x.as_str() {
                *x = serde_json::Value::String(s.trim_matches('"').to_string());
            }
        }
        if let Some(x) = m.get_mut("output_buffering")
            && matches!(x.as_str(), Some("" | "0"))
        {
            *x = serde_json::Value::String("off".into());
        }
    }
    v
}

fn php_profile(b: &mut Builder<'_>) {
    let Some(backend) = b.s.php_backend else {
        b.warnings.push("plan-php-backend-missing".into());
        return;
    };
    let new = php::web_station_profile(b.p, b.facts, b.s.php_profile_uuid.as_deref(), backend);
    let mut new = php::onto_current(b.p, b.s.php_profile.as_ref(), new);
    php::keep_session_path(&mut new, b.s.php_profile.as_ref());
    // The observation masks the session password; compare without it.
    let before = b.s.php_profile.as_ref().map(|v| without_session_secret(&pretty_profile(&comparable(v)))).unwrap_or_default();
    let after = without_session_secret(&pretty_profile(&comparable(&new)));
    if before == after {
        return;
    }
    push_php_profile(b, new, before, after);
}

/// A change of the Web Station profile: only the manager's values; the
/// helper keeps every other value as Web Station has it.
fn push_php_profile(b: &mut Builder<'_>, new: serde_json::Value, before: String, after: String) {
    let managed = php::managed_ini(b.p);
    push_php_profile_with(b, new, before, after, managed);
}

fn push_php_profile_with(b: &mut Builder<'_>, new: serde_json::Value, before: String, after: String, managed: Vec<String>) {
    if !b.s.profile_shared_with.is_empty() && !b.warnings.iter().any(|w| w == "plan-php-profile-shared") {
        b.warnings.push("plan-php-profile-shared".into());
    }
    let name = new.get("profile_name").and_then(serde_json::Value::as_str).unwrap_or(&b.p.runtime.php_profile).to_string();
    let target = format!("php-profile:{name}");
    let profile = php::request_profile(&new, &managed);
    b.push(
        "change-php-profile",
        &target,
        diff(&before, &after, &target),
        Request::WebStation { call: WebStation::PhpProfile { profile, managed, keep: true }, backup: b.plan_id.into() },
    );
}

/// A PHP profile of its own for the installation: a copy of the shared one
/// under `name`, given to its Web Station service only. No value changes.
pub fn own_php_profile(s: &Surroundings, name: &str, plan_id: &str) -> Option<Step> {
    let (Some(service), Some(from)) = (s.service_id.clone(), s.php_profile_uuid.clone()) else { return None };
    let current = s.php_profile.as_ref().and_then(|p| p.get("profile_name")).and_then(serde_json::Value::as_str).unwrap_or_default();
    let target = format!("php-profile:{name}");
    let before = format!("php profile = {current}\n");
    let after = format!("php profile = {name}\n");
    let mut args = BTreeMap::new();
    args.insert("name".to_string(), name.to_string());
    Some(Step {
        change: Change {
            id: format!("{plan_id}-1"),
            title: "change-php-profile-own".into(),
            args,
            target: target.clone(),
            diff: diff(&before, &after, &target),
            values: Vec::new(),
        },
        request: Request::WebStation { call: WebStation::OwnPhpProfile { service, from, name: name.to_string() }, backup: plan_id.into() },
    })
}

/// `redis` in the list of extensions Web Station offers.
fn list_redis(b: &mut Builder<'_>) {
    let php = b.p.runtime.php_version.clone();
    b.push(
        "change-extension-list",
        &format!("{}/{}", extension_list::package(&php), extension_list::FILE),
        "+ redis\n".into(),
        Request::ListRedisExtension { php, backup: b.plan_id.into() },
    );
}

/// The extension `redis` in the PHP profile; nothing else changes.
fn fpm_redis(b: &mut Builder<'_>) {
    let (Some(backend), Some(current)) = (b.s.php_backend, b.s.php_profile.clone()) else {
        b.warnings.push("plan-php-profile-missing".into());
        return;
    };
    let mut new = current.clone();
    if let Some(uuid) = &b.s.php_profile_uuid {
        new["uuid"] = serde_json::json!(uuid);
    }
    new["backend"] = serde_json::json!(backend);
    let Some(list) = new.get_mut("extensions").and_then(serde_json::Value::as_array_mut) else { return };
    if list.iter().any(|e| e == "redis") {
        return;
    }
    list.push(serde_json::json!("redis"));
    let before = without_session_secret(&pretty_profile(&comparable(&current)));
    let after = without_session_secret(&pretty_profile(&comparable(&new)));
    push_php_profile_with(b, new, before, after, Vec::new());
}

/// The PHP values of the profile in the current Web Station profile:
/// extensions, `open_basedir` and the worker settings stay as they are.
fn php_values(b: &mut Builder<'_>) {
    let Some(backend) = b.s.php_backend else {
        b.warnings.push("plan-php-backend-missing".into());
        return;
    };
    let Some(current) = b.s.php_profile.clone() else {
        b.warnings.push("plan-php-profile-missing".into());
        return;
    };
    let mut new = php::web_station_profile(b.p, b.facts, b.s.php_profile_uuid.as_deref(), backend);
    // Extensions and workers are not part of these settings; open_basedir
    // follows the target (which an adoption keeps as found).
    for key in ["extensions", "fpm_settings", "profile_name"] {
        if let Some(v) = current.get(key)
            && !(v.is_string() && v.as_str() == Some(""))
        {
            new[key] = v.clone();
        }
    }
    // Redis needs its extension in PHP-FPM, or every page fails.
    if config::redis::in_use(b.p)
        && let Some(serde_json::Value::Array(list)) = new.get_mut("extensions")
        && !list.iter().any(|e| e == "redis")
    {
        list.push(serde_json::json!("redis"));
    }
    // Values the target does not set keep their current values; all others
    // follow the target, which keeps what an adoption found.
    if let (Some(serde_json::Value::Object(cur)), Some(serde_json::Value::Object(wanted))) =
        (current.get("php_settings"), new.get_mut("php_settings"))
    {
        for (k, v) in cur {
            if !wanted.contains_key(k) && !b.p.kept.php_ini.get(k).is_some_and(String::is_empty) {
                wanted.insert(k.clone(), v.clone());
            }
        }
    }
    let mut new = php::onto_current(b.p, Some(&current), new);
    let mut managed = php::managed_ini(b.p);
    // A single improvement: its own values from the target, everything
    // else as the profile has it now.
    if let Some(l) = b.s.limit.clone() {
        let mut only = current.clone();
        for key in ["uuid", "backend", "profile_name"] {
            if let Some(v) = new.get(key) {
                only[key] = v.clone();
            }
        }
        if let (Some(serde_json::Value::Object(cur)), Some(serde_json::Value::Object(wanted))) =
            (only.get_mut("php_settings"), new.get("php_settings"))
        {
            for k in &l.ini {
                match wanted.get(k) {
                    Some(v) => {
                        cur.insert(k.clone(), v.clone());
                    }
                    None => {
                        cur.remove(k);
                    }
                }
            }
        }
        if l.open_basedir {
            only["open_basedir"] = new["open_basedir"].clone();
            only["custom_open_basedir"] = serde_json::json!(true);
        }
        if let (Some(serde_json::Value::Array(have)), Some(serde_json::Value::Array(list))) =
            (new.get("extensions"), only.get_mut("extensions"))
            && have.iter().any(|e| e == "redis")
            && !list.iter().any(|e| e == "redis")
        {
            list.push(serde_json::json!("redis"));
        }
        new = only;
        managed = l.ini.clone();
    }
    php::keep_session_path(&mut new, Some(&current));
    // The observation masks the session password; compare without it.
    let before = without_session_secret(&pretty_profile(&comparable(&current)));
    let after = without_session_secret(&pretty_profile(&comparable(&new)));
    if before == after {
        return;
    }
    push_php_profile_with(b, new, before, after, managed);
}

/// The Nextcloud values the settings page shows, nothing else: region,
/// maintenance window, log, folders, domains, URL and background jobs.
fn settings_config(b: &mut Builder<'_>) {
    const KEYS: &[&str] = &[
        "overwrite.cli.url",
        "default_phone_region",
        "maintenance_window_start",
        "loglevel",
        "log_rotate_size",
        "tempdirectory",
        "cache_path",
        "logtimezone",
    ];
    // A single improvement plans only its own keys.
    let allowed = |key: &str| b.s.limit.as_ref().is_none_or(|l| l.nextcloud.iter().any(|k| k == key));
    // It may name a value the settings page has no field for; caches have
    // steps of their own.
    let named = |key: &str| b.s.limit.is_some() && key != "redis" && !key.starts_with("memcache.");
    let wanted: Vec<_> = nextcloud::wanted_system(b.p)
        .into_iter()
        .chain(nextcloud::retention_system(b.p).into_iter().filter(|_| b.s.limit.is_some()))
        .filter(|(k, _, _)| (KEYS.contains(&k[0].as_str()) || k[0] == "trusted_domains" || named(&k[0])) && allowed(&k[0]))
        .collect();
    let differences = nextcloud::system_differences(&wanted, &b.o.system_config);
    for (key, value, kind) in &wanted {
        let joined = key.join(".");
        if differences.iter().any(|(k, _, _)| *k == joined) {
            let mut args = vec!["config:system:set".to_string()];
            args.extend(key.iter().cloned());
            args.push(format!("--value={value}"));
            args.push(format!("--type={kind}"));
            b.occ("change-nc-system", args);
        }
    }
    let apps = b.s.limit.as_ref().map(|l| l.apps.clone()).unwrap_or_default();
    for (app, key, value) in nextcloud::wanted_app(b.p) {
        let name = format!("{app}.{key}");
        let on_page = b.s.limit.is_none() && name == "files.default_quota";
        if (on_page || apps.contains(&name)) && b.o.app_config.get(&name) != Some(&value) {
            b.occ("change-nc-app", vec!["config:app:set".into(), app.into(), key.into(), format!("--value={value}")]);
        }
    }
    // Emptied folders and removed domains go away.
    for (key, empty) in [
        ("tempdirectory", b.p.paths.temp.is_empty()),
        ("cache_path", b.p.nextcloud.cache_path.is_empty()),
        ("default_phone_region", b.p.nextcloud.default_phone_region.is_empty()),
        ("logtimezone", b.p.nextcloud.log_timezone.is_empty()),
    ] {
        if empty && allowed(key) && b.o.system_config.contains_key(key) {
            b.occ("change-nc-system", vec!["config:system:delete".into(), key.into()]);
        }
    }
    let count = nextcloud::trusted_domains(b.p).len();
    if allowed("trusted_domains")
        && let Some(serde_json::Value::Array(current)) = b.o.system_config.get("trusted_domains")
    {
        for i in (count..current.len()).rev() {
            b.occ("change-nc-system", vec!["config:system:delete".into(), "trusted_domains".into(), i.to_string()]);
        }
    }
    let mode = nextcloud::background_mode(b.p);
    if b.s.limit.as_ref().is_none_or(|l| l.background) && b.o.background_mode.as_deref() != Some(mode) {
        b.occ("change-nc-cron", vec![format!("background:{mode}")]);
    }
}

/// `auth=…` of a Redis session path as one neutral word, quotes dropped.
fn without_session_secret(text: &str) -> String {
    text.lines()
        .map(|l| {
            let Some(i) = l.find("auth=") else { return l.to_string() };
            let rest = &l[i + 5..];
            let end = rest.find('&').unwrap_or(rest.len());
            format!("{}auth=<secret>{}", l[..i].replace('"', ""), rest[end..].replace('"', ""))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The profile fields that matter, one per line, for diffs.
pub fn pretty_profile(v: &serde_json::Value) -> String {
    let mut out = String::new();
    for key in ["profile_name", "profile_desc", "enable_cache", "display_errors", "enable_xdebug", "custom_open_basedir", "open_basedir"] {
        if let Some(x) = v.get(key) {
            out.push_str(&format!("{key} = {}\n", x.as_str().map_or_else(|| x.to_string(), str::to_string)));
        }
    }
    if let Some(serde_json::Value::Object(f)) = v.get("fpm_settings") {
        for (k, x) in f {
            out.push_str(&format!("fpm.{k} = {}\n", x.as_str().map_or_else(|| x.to_string(), str::to_string)));
        }
    }
    if let Some(serde_json::Value::Array(e)) = v.get("extensions") {
        let mut list: Vec<String> = e.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        list.sort();
        out.push_str(&format!("extensions = {}\n", list.join(" ")));
    }
    if let Some(serde_json::Value::Object(m)) = v.get("php_settings") {
        for (k, x) in m {
            out.push_str(&format!("{k} = {}\n", x.as_str().map_or_else(|| x.to_string(), str::to_string)));
        }
    }
    out
}

fn nginx_conf(b: &mut Builder<'_>) {
    let (Some(service), Some(uuid)) = (b.s.service_id.clone(), b.s.php_profile_uuid.clone()) else {
        b.warnings.push("plan-nginx-service-missing".into());
        return;
    };
    let Some(target) = nginx::user_conf_path(&service) else { return };
    let socket = format!("/run/php-fpm/php-{uuid}.sock");
    let content = nginx::native_user_conf(b.p, &socket);
    b.write_file("change-nginx-conf", ManagedFile::NginxUserConf { service }, &target, content);
}

fn nc_config(b: &mut Builder<'_>) {
    // The cache keys come from `cache_config`, in their own order.
    let wanted: Vec<_> =
        nextcloud::wanted_system(b.p).into_iter().filter(|(k, _, _)| k[0] != "redis" && !k[0].starts_with("memcache.")).collect();
    let differences = nextcloud::system_differences(&wanted, &b.o.system_config);
    for (key, value, kind) in &wanted {
        let joined = key.join(".");
        if differences.iter().any(|(k, _, _)| *k == joined) {
            let mut args = vec!["config:system:set".to_string()];
            args.extend(key.iter().cloned());
            args.push(format!("--value={value}"));
            args.push(format!("--type={kind}"));
            b.occ("change-nc-system", args);
        }
    }
    for (app, key, value) in nextcloud::wanted_app(b.p) {
        let current = b.o.app_config.get(&format!("{app}.{key}"));
        if current != Some(&value) {
            b.occ("change-nc-app", vec!["config:app:set".into(), app.into(), key.into(), format!("--value={value}")]);
        }
    }
    let mode = nextcloud::background_mode(b.p);
    if b.o.background_mode.as_deref() != Some(mode) {
        b.occ("change-nc-cron", vec![format!("background:{mode}")]);
    }
    if b.p.runtime.kind == RuntimeKind::Native
        && !b.p.kept.unset("htaccess.RewriteBase")
        && b.o.system_config.get("htaccess.RewriteBase").and_then(|v| v.as_str()) != Some("/")
        && b.p.runtime.web_server == WebServer::Apache
    {
        b.occ("change-nc-htaccess", vec!["maintenance:update:htaccess".into()]);
    }
}

fn db_config(b: &mut Builder<'_>) {
    if b.p.kept.leave_containers {
        return;
    }
    match b.p.database.kind {
        DatabaseKind::MariadbContainer if !b.s.project_managed => b.warnings.push("plan-db-not-managed".into()),
        DatabaseKind::MariadbContainer => {
            let project = b.p.paths.project.clone();
            // Natively Nextcloud reaches MariaDB through the socket only; in
            // containers it talks to it over the project network.
            let socket = (b.p.runtime.kind == RuntimeKind::Native).then_some("/run/mysqld/mysqld.sock");
            let cnf = mariadb::server_cnf(b.p, socket);
            let start = b.steps.len();
            b.write_file(
                "change-db-config",
                ManagedFile::MariadbCnf { project: project.clone() },
                &format!("{project}/conf/mariadb.cnf"),
                cnf,
            );
            // The container's time zone lives in the compose file.
            let before = b.steps.len();
            if b.p.runtime.kind == RuntimeKind::Native {
                b.write_file(
                    "change-compose",
                    ManagedFile::Compose { project: project.clone() },
                    &format!("{project}/compose.yaml"),
                    compose::native_services(b.p),
                );
            }
            // Nothing changed: no restart.
            if b.steps.len() > start {
                let action = if b.steps.len() > before { ComposeAction::Up } else { ComposeAction::Restart };
                b.push("change-db-restart", &project, "restart mariadb\n".into(), Request::Compose { project: project.clone(), action });
            }
        }
        DatabaseKind::Mariadb10Package => {
            let cnf = mariadb::server_cnf(b.p, None).replace("[mysqld]\n", "").replace("[client]\n", "");
            let body: String =
                cnf.lines().filter(|l| !l.starts_with('#') && !l.starts_with("default_character_set")).map(|l| format!("{l}\n")).collect();
            b.write_block("change-db-config", BlockFile::Mariadb10Cnf, "/var/packages/MariaDB10/etc/my.cnf", format!("[mysqld]\n{body}"));
            b.warnings.push("plan-mariadb10-restart".into());
        }
        _ => b.warnings.push("plan-db-not-managed".into()),
    }
}

fn redis_config(b: &mut Builder<'_>) {
    if b.p.kept.leave_containers {
        return;
    }
    if b.p.cache.kind != CacheKind::RedisContainer || (!b.s.project_managed && b.p.cache.project.is_empty()) {
        b.warnings.push("plan-redis-not-managed".into());
        return;
    }
    let project = config::redis::container_project(b.p);
    b.push(
        "change-secret-redis",
        "secret:redis_password",
        "+ password (random)\n".into(),
        Request::EnsureSecret { name: config::secret::REDIS.into() },
    );
    let socket_dir = (b.p.runtime.kind == RuntimeKind::Native).then_some("/run/redis");
    b.write_file(
        "change-redis-config",
        ManagedFile::RedisConf { project: project.clone() },
        &format!("{project}/conf/redis.conf"),
        redis::redis_conf(b.p, socket_dir),
    );
    b.write_file(
        "change-compose-env",
        ManagedFile::ComposeEnv { project: project.clone() },
        &format!("{project}/.env"),
        compose::env_file(b.p),
    );
    b.push(
        "change-redis-restart",
        &project,
        "restart redis\n".into(),
        Request::Compose { project: project.clone(), action: ComposeAction::Restart },
    );
    b.occ(
        "change-nc-system",
        vec![
            "config:system:set".into(),
            "redis".into(),
            "password".into(),
            format!("--value={}", config::secret(config::secret::REDIS)),
            "--type=string".into(),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;
    use ncm_api::{InstanceKind, TemplateId};

    fn setup() -> (Profile, Observed, SystemFacts, InstanceRef, Surroundings) {
        let facts = SystemFacts { memory_mb: 8192, ..SystemFacts::default() };
        let mut p = templates::build(TemplateId::Recommended, &facts);
        p.hostname = "cloud.example.com".into();
        let o = Observed { installed: true, webroot: p.paths.webroot.clone(), background_mode: Some("ajax".into()), ..Observed::default() };
        let i = InstanceRef { kind: InstanceKind::Native, path: p.paths.webroot.clone(), container: String::new(), php: "8.4".into() };
        let s = Surroundings {
            php_profile_uuid: Some("123e4567-e89b-42d3-a456-426614174000".into()),
            php_backend: Some(13),
            cron_name: "Nextcloud cron (nc)".into(),
            ..Surroundings::default()
        };
        (p, o, facts, i, s)
    }

    fn titles(steps: &[Step]) -> Vec<String> {
        steps.iter().map(|s| s.change.title.clone()).collect()
    }

    #[test]
    fn redis_container_of_its_own_for_adopted_installations() {
        let (mut p, mut o, facts, i, mut s) = setup();
        p.cache.kind = CacheKind::RedisContainer;
        // The database project belongs to someone else.
        s.project_managed = false;
        let (steps, warnings) = build(&[Fix::RedisSwitch], &p, &o, &facts, &i, &s, "plan1");
        assert!(steps.is_empty() && warnings == ["plan-redis-project-needed"]);
        p.cache.project = "/volume1/docker/nc-redis".into();
        o.system_config.insert("memcache.local".into(), serde_json::json!("\\OC\\Memcache\\APCu"));
        let (steps, warnings) = build(&[Fix::RedisSwitch], &p, &o, &facts, &i, &s, "plan1");
        assert!(warnings.is_empty(), "{warnings:?}");
        let t = titles(&steps);
        let at = |x: &str| t.iter().position(|y| y == x).unwrap_or_else(|| panic!("{x} in {t:?}"));
        assert!(at("change-compose") < at("change-folder") && at("change-redis-start") < at("change-redis-check"));
        assert!(at("change-redis-check") < at("change-nc-cache") && at("change-nc-cache") < at("change-redis-verify"));
        let compose = steps.iter().find(|s| s.change.title == "change-compose").unwrap();
        assert!(compose.change.diff.contains("nc-redis-redis") && !compose.change.diff.contains("mariadb"));
        for step in &steps {
            crate::protocol::precheck(&step.request).unwrap_or_else(|e| panic!("{e}: {:?}", step.request));
        }
        // The socket in config.php is the new project's.
        assert!(steps.iter().any(|s| s.change.diff.contains("/volume1/docker/nc-redis/sockets/redis/redis.sock")));
    }

    #[test]
    fn external_redis_and_back_to_apcu() {
        let (mut p, mut o, facts, i, s) = setup();
        p.cache.kind = CacheKind::RedisExternal;
        p.cache.external = ncm_api::RedisEndpoint { host: "cache.example.com".into(), port: 6380, socket: String::new(), password: true };
        let (steps, _) = build(&[Fix::RedisSwitch], &p, &o, &facts, &i, &s, "plan1");
        let check = steps.iter().find(|s| s.change.title == "change-redis-check").unwrap();
        assert!(
            matches!(&check.request, Request::RedisCheck { host, port: 6380, secret: Some(n), .. } if host == "cache.example.com" && n == "redis_external_password")
        );
        assert!(steps.iter().any(|s| s.change.diff.contains("@@NCM_SECRET:redis_external_password@@")));
        for step in &steps {
            crate::protocol::precheck(&step.request).unwrap_or_else(|e| panic!("{e}: {:?}", step.request));
        }
        // Back to APCu: roles go first, then the redis entry; nothing is checked.
        o.system_config.insert("memcache.locking".into(), serde_json::json!("\\OC\\Memcache\\Redis"));
        o.system_config.insert("redis".into(), serde_json::json!({"host": "cache.example.com", "port": 6380}));
        p.cache.kind = CacheKind::ApcuOnly;
        p.php.sessions_in_redis = false;
        let (steps, _) = build(&[Fix::RedisSwitch], &p, &o, &facts, &i, &s, "plan1");
        let args: Vec<String> = steps
            .iter()
            .filter_map(|s| match &s.request {
                Request::Occ { args, .. } if args[0] == "config:system:delete" => Some(args[1..].join(".")),
                _ => None,
            })
            .collect();
        assert_eq!(args, ["memcache.locking", "redis"]);
        assert!(!titles(&steps).iter().any(|t| t.starts_with("change-redis-")));
    }

    #[test]
    fn redis_brings_its_php_extension() {
        let (mut p, o, facts, i, mut s) = setup();
        s.php_profile = Some(
            serde_json::json!({"profile_name": "NC", "open_basedir": "/volume1/web/nextcloud", "extensions": ["gd", "intl"], "fpm_settings": {}, "php_settings": {}}),
        );
        p.cache.kind = CacheKind::RedisContainer;
        let (steps, _) = build(&[Fix::SettingsPhp], &p, &o, &facts, &i, &s, "plan1");
        let profile = steps.iter().find_map(|s| match &s.request {
            Request::WebStation { call: WebStation::PhpProfile { profile, .. }, .. } => Some(profile.clone()),
            _ => None,
        });
        let ext = profile.unwrap()["extensions"].clone();
        assert!(ext.as_array().unwrap().iter().any(|e| e == "redis") && ext.as_array().unwrap().iter().any(|e| e == "intl"));
    }

    #[test]
    fn unchanged_redis_plans_nothing() {
        let (mut p, mut o, facts, i, mut s) = setup();
        p.cache.kind = CacheKind::RedisContainer;
        s.project_managed = true;
        for (k, v, _) in nextcloud::cache_system(&p) {
            if k.len() == 1 {
                o.system_config.insert(k[0].clone(), serde_json::json!(v));
            } else {
                let entry = o.system_config.entry(k[0].clone()).or_insert(serde_json::json!({}));
                entry[&k[1]] = serde_json::json!(v);
            }
        }
        o.secrets.insert("redis.password".into(), true);
        s.files.insert(file_key(&ManagedFile::Compose { project: p.paths.project.clone() }), compose::native_services(&p));
        s.files.insert(file_key(&ManagedFile::RedisConf { project: p.paths.project.clone() }), redis::redis_conf(&p, Some("/run/redis")));
        let (steps, warnings) = build(&[Fix::RedisSwitch], &p, &o, &facts, &i, &s, "plan1");
        assert!(steps.is_empty() && warnings.is_empty(), "{:?}", titles(&steps));
    }

    #[test]
    fn package_redis_needs_the_package() {
        let (mut p, o, facts, i, mut s) = setup();
        p.cache.kind = CacheKind::RedisPackage;
        let (steps, warnings) = build(&[Fix::RedisSwitch], &p, &o, &facts, &i, &s, "plan1");
        assert!(steps.is_empty() && warnings == ["plan-redis-package-missing"]);
        s.redis_package = true;
        let (steps, _) = build(&[Fix::RedisSwitch], &p, &o, &facts, &i, &s, "plan1");
        assert!(titles(&steps).starts_with(&[
            "change-secret-redis".into(),
            "change-redis-package".into(),
            "change-redis-package-restart".into()
        ]));
    }

    #[test]
    fn settings_change_only_their_keys() {
        let (mut p, mut o, facts, i, s) = setup();
        o.system_config.insert("tempdirectory".into(), serde_json::json!("/volume1/tmp/nc"));
        o.system_config.insert("trusted_domains".into(), serde_json::json!(["cloud.example.com", "old.example.com"]));
        o.background_mode = Some("cron".into());
        p.nextcloud.default_phone_region = "DE".into();
        p.nextcloud.trusted_domains = vec!["cloud.example.com".into()];
        p.paths.temp = String::new();
        let (steps, _) = build(&[Fix::SettingsNextcloud], &p, &o, &facts, &i, &s, "plan1");
        let shown: Vec<String> = steps
            .iter()
            .filter_map(|s| match &s.request {
                Request::Occ { args, .. } => Some(args.join(" ")),
                _ => None,
            })
            .collect();
        assert!(shown.iter().any(|a| a.starts_with("config:system:set default_phone_region --value=DE")), "{shown:?}");
        assert!(shown.contains(&"config:system:delete tempdirectory".to_string()));
        assert!(shown.contains(&"config:system:delete trusted_domains 1".to_string()));
        assert!(!shown.iter().any(|a| a.contains("memcache") || a.contains("redis") || a.contains("config:app:set")), "{shown:?}");
    }

    #[test]
    fn database_networking_follows_the_runtime() {
        let (mut p, o, facts, i, mut s) = setup();
        s.project_managed = true;
        let cnf = |p: &Profile| {
            let (steps, _) = build(&[Fix::DbConfig], p, &o, &facts, &i, &s, "plan1");
            steps.iter().find(|s| s.change.title == "change-db-config").map(|s| s.change.diff.clone()).unwrap_or_default()
        };
        p.database.kind = DatabaseKind::MariadbContainer;
        assert!(cnf(&p).contains("skip_networking"));
        p.runtime.kind = RuntimeKind::Docker;
        let docker = cnf(&p);
        assert!(docker.contains("character_set_server") && !docker.contains("skip_networking"), "{docker}");
    }

    #[test]
    fn plans_have_diffs_and_requests() {
        let (p, o, facts, i, s) = setup();
        let (steps, warnings) =
            build(&[Fix::PhpCli, Fix::ApacheConf, Fix::NextcloudConfig, Fix::PhpProfile, Fix::CronTask], &p, &o, &facts, &i, &s, "plan1");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(steps.iter().any(|s| s.change.title == "change-php-cli" && s.change.diff.contains("+extension = apcu.so")));
        assert!(steps.iter().any(|s| s.change.target == apache::USER_CONF));
        assert!(steps.iter().any(|s| s.change.title == "change-nc-cron"));
        assert!(steps.iter().any(|s| matches!(&s.request, Request::WebStation { call: WebStation::PhpProfile { .. }, .. })));
        // Every request passes the helper's precheck.
        for step in &steps {
            crate::protocol::precheck(&step.request).unwrap_or_else(|e| panic!("{e}: {:?}", step.request));
        }
        // Order is stable: PHP profile before the CLI file.
        let first = steps.iter().position(|s| s.change.title == "change-php-profile").unwrap();
        let cli = steps.iter().position(|s| s.change.title == "change-php-cli").unwrap();
        assert!(first < cli);
    }

    #[test]
    fn unchanged_files_give_no_steps() {
        let (p, o, facts, i, mut s) = setup();
        s.files.insert(block_key(BlockFile::ApacheUserConf), apache::user_conf_block(&p));
        let (steps, _) = build(&[Fix::ApacheConf], &p, &o, &facts, &i, &s, "plan2");
        assert!(steps.is_empty());
    }

    #[test]
    fn secrets_never_show_in_diffs() {
        let (p, o, facts, i, s) = setup();
        let (steps, _) = build(&[Fix::PhpProfile, Fix::NextcloudConfig], &p, &o, &facts, &i, &s, "plan3");
        for step in steps {
            assert!(
                !step.change.diff.to_lowercase().contains("password=") || step.change.diff.contains("@@NCM_SECRET"),
                "{}",
                step.change.diff
            );
        }
    }
}
