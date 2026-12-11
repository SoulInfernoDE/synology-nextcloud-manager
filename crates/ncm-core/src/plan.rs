//! Plans: the changes that fix findings or bring the system to the profile.
//!
//! A plan is computed completely before anything happens: each step has a
//! diff for the user and the helper request that makes the change. The
//! agent backs up every target before the first step and can restore it.

use std::collections::BTreeMap;

use ncm_api::{CacheKind, Change, DatabaseKind, Observed, Profile, RuntimeKind, SystemFacts, WebServer};
use serde::{Deserialize, Serialize};

use crate::config::{self, apache, compose, mariadb, nextcloud, nginx, php, redis, sysctl};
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
        self.steps.push(Step { change: Change { id, title: title.into(), args: BTreeMap::new(), target: target.into(), diff }, request });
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
    fixes.sort();
    fixes.dedup();
    let mut b = Builder { p, o, facts, instance, s, plan_id, steps: Vec::new(), warnings: Vec::new() };
    let native = p.runtime.kind == RuntimeKind::Native;
    for fix in fixes {
        match fix {
            Fix::PhpProfile if native => php_profile(&mut b),
            Fix::PhpCli if native => {
                let ini = php::cli_ini(p);
                let target = format!("{}/{}", php::cli_ini_dir(&p.runtime.php_version), php::CLI_INI_NAME);
                b.write_file("change-php-cli", ManagedFile::PhpCliIni { php: p.runtime.php_version.clone() }, &target, ini);
            }
            Fix::ApacheConf if native => {
                b.write_block("change-apache-conf", BlockFile::ApacheUserConf, apache::USER_CONF, apache::user_conf_block(p));
            }
            Fix::NginxConf if native => nginx_conf(&mut b),
            Fix::Sysctl => {
                let before = b.steps.len();
                b.write_block("change-sysctl", BlockFile::Sysctl, sysctl::FILE, sysctl::block(&p.kernel.values));
                if b.steps.len() > before || o.sysctl.iter().any(|(k, v)| p.kernel.values.get(k).is_some_and(|w| w != v)) {
                    b.push("change-sysctl-apply", "sysctl", String::new(), Request::SysctlApply);
                }
            }
            Fix::NextcloudConfig => nc_config(&mut b),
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
                b.push("change-cron-task", &format!("dsm-task:{}", spec.name), diff(&before, &after, "task"), Request::CronTask { spec });
            }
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
            Fix::WebService => {
                if let Some(portal) = &s.portal_id {
                    b.push(
                        "change-portal-hsts",
                        &format!("portal:{portal}"),
                        "+ hsts\n".into(),
                        Request::WebStation { call: WebStation::PortalHsts { portal: portal.clone(), hsts: true }, backup: plan_id.into() },
                    );
                }
            }
            Fix::MaintenanceOff => b.occ("change-maintenance-off", vec!["maintenance:mode".into(), "--off".into()]),
            _ => b.warnings.push("plan-fix-not-for-runtime".into()),
        }
    }
    (b.steps, b.warnings)
}

fn php_profile(b: &mut Builder<'_>) {
    let Some(backend) = b.s.php_backend else {
        b.warnings.push("plan-php-backend-missing".into());
        return;
    };
    let new = php::web_station_profile(b.p, b.facts, b.s.php_profile_uuid.as_deref(), backend);
    let before = b.s.php_profile.as_ref().map(pretty_profile).unwrap_or_default();
    let after = pretty_profile(&new);
    if before == after {
        return;
    }
    let target = format!("php-profile:{}", b.p.runtime.php_profile);
    b.push(
        "change-php-profile",
        &target,
        diff(&before, &after, &target),
        Request::WebStation { call: WebStation::PhpProfile { profile: new }, backup: b.plan_id.into() },
    );
}

/// The profile fields that matter, one per line, for diffs.
pub fn pretty_profile(v: &serde_json::Value) -> String {
    let mut out = String::new();
    for key in ["profile_name", "open_basedir"] {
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
    let redis_socket = (b.p.cache.kind != CacheKind::ApcuOnly && b.p.cache.socket && b.p.runtime.kind == RuntimeKind::Native)
        .then(|| php::redis_socket(b.p));
    let wanted = nextcloud::wanted_system(b.p, redis_socket.as_deref());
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
    if b.o.background_mode.as_deref() != Some("cron") {
        b.occ("change-nc-cron", vec!["background:cron".into()]);
    }
    if b.p.runtime.kind == RuntimeKind::Native
        && b.o.system_config.get("htaccess.RewriteBase").and_then(|v| v.as_str()) != Some("/")
        && b.p.runtime.web_server == WebServer::Apache
    {
        b.occ("change-nc-htaccess", vec!["maintenance:update:htaccess".into()]);
    }
}

fn db_config(b: &mut Builder<'_>) {
    match b.p.database.kind {
        DatabaseKind::MariadbContainer if !b.s.project_managed => b.warnings.push("plan-db-not-managed".into()),
        DatabaseKind::MariadbContainer => {
            let project = b.p.paths.project.clone();
            // Natively Nextcloud reaches MariaDB through the socket only; in
            // containers it talks to it over the project network.
            let socket = (b.p.runtime.kind == RuntimeKind::Native).then_some("/run/mysqld/mysqld.sock");
            let cnf = mariadb::server_cnf(b.p, socket);
            b.write_file(
                "change-db-config",
                ManagedFile::MariadbCnf { project: project.clone() },
                &format!("{project}/conf/mariadb.cnf"),
                cnf,
            );
            b.push(
                "change-db-restart",
                &project,
                "restart mariadb\n".into(),
                Request::Compose { project: project.clone(), action: ComposeAction::Restart },
            );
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
    if b.p.cache.kind != CacheKind::RedisContainer || !b.s.project_managed {
        b.warnings.push("plan-redis-not-managed".into());
        return;
    }
    let project = b.p.paths.project.clone();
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
