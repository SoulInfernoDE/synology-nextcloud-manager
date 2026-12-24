//! What the agent does: discover, check, plan, apply, restore, update and
//! install, built from helper requests.

use std::collections::BTreeMap;
use std::sync::Arc;

use ncm_api::{
    ApiError, CacheKind, DatabaseKind, Finding, InstallRequest, InstanceKind, Observed, Plan, PlanRequest, Profile, RuntimeKind,
    SettingsArea, Severity, StepState, SystemFacts, UpdateRequest, WebServer,
};
use ncm_core::config::{self, apache, compose, mariadb, nginx, php, redis};
use ncm_core::own_service::{self, OwnKind};
use ncm_core::plan::{self, Step, Surroundings};
use ncm_core::protocol::{BlockFile, ComposeAction, CronSpec, InstanceRef, ManagedFile, PermissionMode, Request, WebStation};
use ncm_core::rules::{self, Fix};
use serde_json::{Value, json};

use crate::app::{App, StoredPlan};
use crate::jobs::{self, Run, Spec, step};
use crate::state::{InstanceRecord, instance_id};

pub type Outcome = Result<Option<Value>, ApiError>;

pub fn helper_error(e: &crate::helper_client::HelperError) -> ApiError {
    let code = e.code();
    // Move package errors have texts of their own (a wrong passphrase, a
    // damaged part), and so do the user's own services; the clients fall back to the general text.
    let message = if (code.starts_with("move-")
        || code.starts_with("own-")
        || code.starts_with("service-")
        || code.starts_with("log-")
        || code == "owner-not-http")
        && code.chars().all(|c| c.is_ascii_lowercase() || c == '-')
    {
        format!("error-{code}")
    } else {
        "error-helper".to_string()
    };
    ApiError::new(&code, &message).with("detail", e.log())
}

/// System facts, refreshed from the helper when possible.
pub fn facts(app: &App) -> SystemFacts {
    if let Ok(v) = app.ask(&Request::Facts)
        && let Ok(f) = serde_json::from_value::<SystemFacts>(v)
    {
        app.store.write(|s| s.system = f.clone());
        return f;
    }
    app.store.read(|s| s.system.clone())
}

/// The profile checks compare against: the user's, or what is there.
/// The manager's recommendation for this installation: the suggested
/// template on the installation's structure.
pub fn recommended_profile(record: &InstanceRecord, observed: &Observed, facts: &SystemFacts) -> Profile {
    let mut rec = ncm_core::adopt::with_template(observed, record.kind, facts, ncm_core::templates::suggested(facts));
    // Where the user put the Redis container is structure, not a value to recommend.
    if let Some(target) = &record.profile
        && rec.cache.kind == target.cache.kind
    {
        rec.cache.project = target.cache.project.clone();
    }
    if record.surroundings.redis_foreign {
        ncm_core::adopt::own_redis(&mut rec, observed);
    }
    rec
}

/// The Redis an installation uses according to its `config.php`.
pub fn redis_use(record: &InstanceRecord, o: &Observed) -> Option<ncm_core::protocol::RedisUse> {
    own_service::used(OwnKind::Redis, &o.system_config, &record.name, &record.container)
}

/// Makes the password of the user's own Redis available for plans, so that
/// nobody has to type what is already in `config.php`.
fn take_redis_password(app: &App, record: &InstanceRecord, o: &Observed, p: &Profile) {
    let current = o.system_config.get("redis").and_then(|r| r.get("host")).and_then(|h| h.as_str());
    let same = config::redis::target(p).is_some_and(|t| current == Some(t.host.as_str()));
    if same && p.cache.kind == ncm_api::CacheKind::RedisExternal && p.cache.external.password {
        // Without it plans stop at "secret missing" before they change anything.
        let _ = app.ask(&Request::TakeRedisPassword { instance: record.reference() });
    }
}

/// The facts with the rules of every time zone the comparison touches.
pub fn zone_facts(facts: &SystemFacts, target: &Profile, o: &Observed) -> SystemFacts {
    let fpm = o.php_fpm.get("date.timezone").cloned().unwrap_or_default();
    let cli = o.php_cli.get("date.timezone").cloned().unwrap_or_default();
    let log = o.system_config.get("logtimezone").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let mut zones = vec![target.php.timezone.as_str(), &target.nextcloud.log_timezone, &fpm, &cli, &log, "UTC"];
    zones.extend(o.php_cli_files.iter().flatten().filter_map(|f| f.values.get("date.timezone")).map(String::as_str));
    crate::zones::with_rules(facts.clone(), &zones)
}

/// Targets, current values and recommendations of an installation.
pub fn settings_report(app: &App, id: &str) -> Result<ncm_api::SettingsReport, ApiError> {
    let record = app.store.read(|s| s.instances.get(id).cloned()).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
    let observed = record.observed.clone().ok_or_else(|| ApiError::new("not-checked", "error-not-checked"))?;
    let target = record.profile.clone().ok_or_else(|| ApiError::new("not-adopted", "error-not-adopted"))?;
    let facts = app.store.read(|s| s.system.clone());
    let recommended = recommended_profile(&record, &observed, &facts);
    let zf = zone_facts(&facts, &target, &observed);
    let mut settings = ncm_core::settings::states(&observed, &target, &recommended, &zf, &record.recommended_seen, &record.kept_choices);
    let database_managed = match target.database.kind {
        ncm_api::DatabaseKind::MariadbContainer => record.surroundings.project_managed,
        ncm_api::DatabaseKind::Mariadb10Package => true,
        _ => false,
    };
    let database_own = observed.own_database.as_ref().filter(|d| !database_managed && d.problem.is_none()).map(|d| d.container.clone());
    if !database_managed && database_own.is_none() {
        for s in settings.iter_mut().filter(|s| s.area == ncm_api::SettingsArea::Database) {
            s.guide = ncm_core::guides::for_setting(&s.key, &s.recommended);
        }
    }
    // A database the user runs is set by the user: its targets are shown,
    // but the manager offers nothing to apply for it.
    let database = database_managed || database_own.is_some();
    let not_applied =
        u32::try_from(settings.iter().filter(|s| !s.applied && (database || s.area != ncm_api::SettingsArea::Database)).count())
            .unwrap_or(0);
    let database_snippet =
        if settings.iter().any(|s| s.area == ncm_api::SettingsArea::Database) { mariadb::user_snippet(&target) } else { String::new() };
    Ok(ncm_api::SettingsReport { settings, not_applied, recommended, database_managed, database_snippet, database_own })
}

/// Remembers the recommendations at the time a target is saved.
/// The user keeps the current value of a setting: it is no longer offered
/// as an improvement while the recommendation stays the same.
pub fn keep_setting(app: &App, id: &str, key: &str) -> Result<(), ApiError> {
    let report = settings_report(app, id)?;
    let state = report.settings.iter().find(|s| s.key == key).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
    let recommended = state.recommended.clone();
    app.store.write(|s| {
        if let Some(r) = s.instances.get_mut(id) {
            r.kept_choices.insert(key.to_string(), recommended);
        }
    });
    Ok(())
}

/// Marks one log message or all as done: entries up to now count no more.
/// The log files stay as they are. `seen: false` takes all marks away.
pub fn mark_logs(app: &App, id: &str, request: &ncm_api::LogSeenRequest) {
    let now = ncm_core::now();
    app.store.write(|s| {
        let Some(r) = s.instances.get_mut(id) else { return };
        if !request.seen {
            r.log_seen.clear();
            return;
        }
        let Some(log) = r.observed.as_mut().and_then(|o| o.log.as_mut()) else { return };
        // Only messages that are there; old marks have done their work.
        let done: Vec<String> =
            log.groups.iter().map(|g| g.key.clone()).filter(|k| !k.is_empty() && request.key.as_ref().is_none_or(|x| x == k)).collect();
        r.log_seen.retain(|_, t| *t + 90 * 86_400 > now);
        r.log_seen.extend(done.iter().map(|k| (k.clone(), now)));
        log.groups.retain(|g| !done.contains(&g.key));
        log.hidden = u32::try_from(r.log_seen.len()).unwrap_or(u32::MAX);
        r.findings.retain(|f| !(f.group == ncm_api::Group::Logs && f.args.get("key").is_some_and(|k| done.contains(k))));
    });
}

pub fn remember_recommendations(record: &mut InstanceRecord, facts: &SystemFacts) {
    if let (Some(target), Some(observed)) = (record.profile.clone(), record.observed.clone()) {
        let recommended = recommended_profile(record, &observed, facts);
        record.recommended_seen = ncm_core::settings::recommendations(&target, &recommended, facts);
    }
}

pub fn effective_profile(record: &InstanceRecord, observed: &Observed, facts: &SystemFacts) -> Profile {
    record
        .profile
        .clone()
        .unwrap_or_else(|| ncm_core::adopt::with_template(observed, record.kind, facts, ncm_core::templates::suggested(facts)))
}

/// Observes an installation and recomputes its findings.
pub fn check(app: &App, id: &str, deep: bool) -> Result<Vec<Finding>, ApiError> {
    let mut record = app.store.read(|s| s.instances.get(id).cloned()).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
    if record.kind == InstanceKind::Aio {
        return Ok(Vec::new());
    }
    let facts = facts(app);
    let value = app.ask(&Request::Observe { instance: record.reference(), deep }).map_err(|e| helper_error(&e))?;
    let mut observed: Observed =
        serde_json::from_value(value).map_err(|e| ApiError::new("helper-protocol", "error-helper").with("detail", e.to_string()))?;
    if let Ok(v) = app.ask(&Request::Logs { instance: record.reference(), seen: record.log_seen.clone() }) {
        observed.log = serde_json::from_value::<ncm_api::LogSummary>(v)
            .ok()
            .map(|l| ncm_api::LogSummary { hidden: u32::try_from(record.log_seen.len()).unwrap_or(u32::MAX), ..l });
    }
    if let Some(db) = &mut observed.database {
        ncm_core::advisor::judge(db, record.observed.as_ref().and_then(|o| o.database.as_ref()));
    }
    let nextcloud_major = observed.nextcloud_version.as_deref().and_then(ncm_core::versions::major);
    observed.service_updates = service_updates(app, &observed, nextcloud_major);
    // Keep deep results when a quick check does not read them.
    if !deep && let Some(old) = &record.observed {
        if observed.setup_checks.is_empty() {
            observed.setup_checks.clone_from(&old.setup_checks);
        }
        if observed.integrity_ok.is_none() {
            observed.integrity_ok = old.integrity_ok;
        }
        if observed.db_missing.is_empty() && old.nextcloud_version == observed.nextcloud_version {
            observed.db_missing.clone_from(&old.db_missing);
        }
    }
    let mut profile = effective_profile(&record, &observed, &facts);
    let surroundings = surroundings(app, &record, &observed, &profile);
    // Adopted before the manager could tell its own containers from others:
    // the target keeps its address and gets the right kind.
    let mut corrected = surroundings.redis_foreign && ncm_core::adopt::own_redis(&mut profile, &observed) && record.profile.is_some();
    // The installation got a PHP profile of its own (or the user gave it
    // another one in Web Station): the target follows the name.
    if record.profile.is_some()
        && let Some(name) = observed.web_service.as_ref().and_then(|w| w.php_profile.clone())
        && !name.is_empty()
        && profile.runtime.php_profile != name
    {
        profile.runtime.php_profile = name;
        corrected = true;
    }
    // The manager's own containers: the target has the image they run, also
    // after an update or a change by hand.
    if record.profile.is_some() {
        for image in observed.service_images.iter().filter(|i| i.managed) {
            let wanted = match image.service {
                ncm_api::ServiceKind::Database => &mut profile.database.image,
                ncm_api::ServiceKind::Cache => &mut profile.cache.image,
            };
            if *wanted != image.image {
                wanted.clone_from(&image.image);
                corrected = true;
            }
        }
    }
    // A PHP value the Web Station profile does not set, where PHP's default
    // already equals the target (such as the package's time zone): it stays
    // unset instead of being written into the profile.
    if record.profile.is_some()
        && profile.runtime.kind == ncm_api::RuntimeKind::Native
        && let Some(settings) = observed.web_profile.as_ref().and_then(|w| w.get("php_settings")).and_then(Value::as_object)
    {
        for (key, value) in ncm_core::config::php::fpm_settings(&profile) {
            if !settings.contains_key(&key)
                && !profile.kept.php_ini.contains_key(&key)
                && observed.php_fpm.get(&key).is_some_and(|now| now.trim_matches('"') == value.trim_matches('"'))
            {
                profile.kept.php_ini.insert(key, String::new());
                corrected = true;
            }
        }
    }
    // A target saved before 0.4.1 does not know the database socket that
    // `dbhost` names (its host is the default `localhost`); it is
    // structure, not a value the user chose.
    if record.profile.is_some()
        && !profile.database.host.contains(":/")
        && let Some(dbhost) = observed.system_config.get("dbhost").and_then(|v| v.as_str()).filter(|h| h.contains(":/"))
    {
        profile.database.host = dbhost.to_string();
        // What PHP has now stays until the user takes the recommendation,
        // even where it differs from the socket learned.
        let mut plain = profile.clone();
        plain.kept.php_ini.clear();
        let generated = ncm_core::config::php::fpm_settings(&plain);
        for key in ["mysqli.default_socket", "pdo_mysql.default_socket"] {
            if let (Some(now), Some(new)) = (observed.php_fpm.get(key), generated.get(key))
                && now.trim_matches('"') != new.trim_matches('"')
                && profile.runtime.kind == ncm_api::RuntimeKind::Native
            {
                profile.kept.php_ini.insert(key.to_string(), now.clone());
            }
        }
        corrected = true;
    }
    // A target saved before 0.4.0 does not know what it keeps: the values a
    // plan would write differently stay as found, and so do the parts the
    // manager did not set up itself. Nothing changes on the NAS.
    if record.adopted && record.profile.is_some() && !record.kept_known {
        let mut kept = ncm_core::adopt::kept_as_found(&profile, &observed, &facts);
        let cli = ncm_core::plan::file_key(&ncm_core::protocol::ManagedFile::PhpCliIni { php: profile.runtime.php_version.clone() });
        // Parts the manager wrote count as its own only for an installation it
        // set up itself (its project carries the marker): the Apache block,
        // the kernel block and the command line file are shared by every
        // installation on the NAS and may stem from another one.
        let own = surroundings.project_managed;
        kept.leave_php_cli = !(own && surroundings.files.get(&cli).is_some_and(|c| c.contains("Manager for Nextcloud")));
        kept.leave_web_conf = !(own && (observed.apache_user_conf_managed || observed.nginx_user_conf_managed));
        kept.leave_sysctl = !(own && observed.sysctl_managed);
        kept.leave_containers = !own;
        profile.kept = kept;
        corrected = true;
    }
    // Targets up to 0.6.5 took over a quota Nextcloud misreads; every change
    // was then refused because of it.
    if record.adopted && !ncm_core::units::valid_quota(&profile.nextcloud.sharing.default_quota) {
        profile.nextcloud.sharing.default_quota.clear();
        corrected = true;
    }
    if corrected {
        record.profile = Some(profile.clone());
    }
    record.surroundings = surroundings.clone();
    if record.adopted {
        take_redis_password(app, &record, &observed, &profile);
    }
    let zf = zone_facts(&facts, &profile, &observed);
    let mut rated = rules::check(&observed, &profile, &zf);
    limit_fixes(&mut rated, &profile, &surroundings);
    let mut findings = rules::findings(&rated);
    // Without an adoption there is no record of what the profile had.
    if !record.adopted {
        findings.retain(|f| f.id != "upd.php_profile_lost");
    }
    // A check about a setting is fixed by taking that setting's recommendation.
    for f in &mut findings {
        if let Some((_, keys)) = ncm_core::settings::FINDING_SETTINGS.iter().find(|(id, _)| *id == f.id) {
            f.settings = keys.iter().map(|k| (*k).to_string()).collect();
        }
    }
    // Checks follow the user's target: a target the user chose on purpose
    // and that is applied is a note, unless the target is unsafe.
    if record.profile.is_some() {
        let recommended = recommended_profile(&record, &observed, &facts);
        let states = ncm_core::settings::states(&observed, &profile, &recommended, &zf, &record.recommended_seen, &record.kept_choices);
        let unsafe_keys: Vec<String> = ncm_core::validate::validate(&profile, &facts)
            .issues
            .into_iter()
            .filter(|i| i.severity == ncm_api::Severity::Critical)
            .map(|i| i.field)
            .collect();
        ncm_core::settings::soften(&mut findings, &states, &unsafe_keys);
        // A button only where it changes something: a fix that would come
        // to nothing is no help, the guide is.
        let instance = record.reference();
        for f in findings.iter_mut().filter(|f| f.fixable && f.severity != ncm_api::Severity::Ok) {
            f.fixable = if f.settings.is_empty() {
                let (mut target, mut around) = (profile.clone(), surroundings.clone());
                let fixes = asked_fixes(&rated, std::slice::from_ref(&f.id), &mut target, &mut around);
                !plan::build(&fixes, &target, &observed, &facts, &instance, &around, "check").0.is_empty()
            } else {
                states
                    .iter()
                    .filter(|s| f.settings.contains(&s.key))
                    .any(|s| ncm_core::settings::improvable(s, &observed, &profile, &recommended, &zf))
            };
            f.needs_step_up &= f.fixable;
        }
    }
    ncm_core::guides::add(&mut findings, &observed, &profile, &record.container);
    if record.adopted {
        own_service::offer(&mut findings, &observed);
        ncm_core::images::offer(&mut findings, &observed);
    }
    app.store.write(|s| {
        if let Some(r) = s.instances.get_mut(id) {
            if r.php.is_empty()
                && let Some(v) = observed.php_version.as_deref().and_then(ncm_core::versions::major_minor)
            {
                r.php = format!("{}.{}", v.0, v.1);
            }
            r.observed = Some(observed.clone());
            r.findings.clone_from(&findings);
            r.surroundings = surroundings;
            if corrected {
                r.profile = Some(profile.clone());
            }
            if r.adopted {
                r.kept_known = true;
            }
            r.checked_at = Some(ncm_core::now());
            // What a container that is just starting does not say is asked
            // again (see `drift::renew`).
            if crate::drift::calm(&observed) {
                r.checked_with = env!("CARGO_PKG_VERSION").into();
            }
            if deep && crate::drift::calm(&observed) {
                r.deep_seen = Some(crate::drift::Versions::now(r, &facts, &observed));
            }
            crate::drift::forget_solved(r);
        }
    });
    Ok(findings)
}

/// Ids and current contents around an installation (for plans).
fn surroundings(app: &App, record: &InstanceRecord, o: &Observed, p: &Profile) -> Surroundings {
    let facts = app.store.read(|s| s.system.clone());
    let mut s = Surroundings {
        php_profile_uuid: o.web_service.as_ref().and_then(|w| w.php_profile_uuid.clone()),
        php_backend: facts.php_backends.get(&p.runtime.php_version).copied(),
        service_id: o.web_service.as_ref().map(|w| w.id.clone()),
        portal_id: o.portal.as_ref().map(|x| x.id.clone()),
        cron_name: o.cron_task.as_ref().map_or_else(|| config::cron::task_name(&record.name), |t| t.name.clone()),
        container: record.container.clone(),
        files: BTreeMap::new(),
        php_profile: None,
        project_managed: false,
        redis_package: false,
        redis_foreign: false,
        profile_shared_with: Vec::new(),
        limit: None,
        cli: None,
    };
    if record.kind == InstanceKind::Native {
        s.php_profile = Some(plan::current_php_profile(o, p));
        s.profile_shared_with = o.web_service.as_ref().map(|w| w.profile_shared_with.clone()).unwrap_or_default();
    }
    let mut files: Vec<ManagedFile> = vec![ManagedFile::PhpCliIni { php: p.runtime.php_version.clone() }];
    if let Some(service) = &s.service_id {
        files.push(ManagedFile::NginxUserConf { service: service.clone() });
    }
    for f in [
        ManagedFile::MariadbCnf { project: p.paths.project.clone() },
        ManagedFile::RedisConf { project: p.paths.project.clone() },
        ManagedFile::ComposeEnv { project: p.paths.project.clone() },
        ManagedFile::Compose { project: p.paths.project.clone() },
    ] {
        files.push(f);
    }
    for f in files {
        if let Ok(v) = app.ask(&Request::ReadFile { file: f.clone() }) {
            if matches!(f, ManagedFile::ComposeEnv { .. }) && v.get("managed").and_then(Value::as_bool) == Some(true) {
                s.project_managed = true;
            }
            if let Some(c) = v.get("content").and_then(Value::as_str) {
                s.files.insert(plan::file_key(&f), c.to_string());
            }
        }
    }
    if let Some(project) = (!p.cache.project.is_empty()).then(|| p.cache.project.clone()) {
        for f in [
            ManagedFile::Compose { project: project.clone() },
            ManagedFile::ComposeEnv { project: project.clone() },
            ManagedFile::RedisConf { project },
        ] {
            if let Ok(v) = app.ask(&Request::ReadFile { file: f.clone() })
                && let Some(c) = v.get("content").and_then(Value::as_str)
            {
                s.files.insert(plan::file_key(&f), c.to_string());
            }
        }
    }
    let uses: Vec<_> = redis_use(record, o).into_iter().collect();
    if let Ok(v) = app.ask(&Request::RedisSources { uses })
        && let Ok(found) = serde_json::from_value::<ncm_api::RedisSources>(v)
    {
        s.redis_package = found.package_installed;
        s.redis_foreign = found.candidates.iter().any(|c| c.kind == ncm_api::RedisCandidateKind::Container && !c.used_by.is_empty());
    }
    for b in [BlockFile::ApacheUserConf, BlockFile::Sysctl, BlockFile::Mariadb10Cnf, BlockFile::RedisPackageConf] {
        if let Ok(v) = app.ask(&Request::ReadBlock { file: b })
            && let Some(c) = v.get("content").and_then(Value::as_str)
        {
            s.files.insert(plan::block_key(b), c.to_string());
        }
    }
    s
}

/// Database and cache fixes exist only for containers the manager created;
/// for anything else a finding stays, but without a fix button.
fn limit_fixes(rated: &mut [rules::Rated], p: &Profile, s: &Surroundings) {
    for r in rated.iter_mut() {
        let allowed = match r.fix {
            Some(Fix::DbConfig) => match p.database.kind {
                ncm_api::DatabaseKind::MariadbContainer => s.project_managed,
                ncm_api::DatabaseKind::Mariadb10Package => true,
                _ => false,
            },
            Some(Fix::RedisConfig) => match p.cache.kind {
                ncm_api::CacheKind::RedisContainer => s.project_managed || !p.cache.project.is_empty(),
                ncm_api::CacheKind::RedisPackage => true,
                _ => false,
            },
            _ => true,
        };
        if !allowed {
            r.fix = None;
            r.finding.fixable = false;
        }
    }
}

/// The fixes of single findings someone asks for. A part the manager left as
/// found is the manager's for this one plan, and a Nextcloud value changes
/// alone.
fn asked_fixes(rated: &[rules::Rated], ids: &[String], p: &mut Profile, s: &mut Surroundings) -> Vec<Fix> {
    let one = match ids {
        [id] => match id.as_str() {
            "sec.https" => Some(("overwriteprotocol", "")),
            "sec.trusted_domains" => Some(("trusted_domains", "")),
            "sec.trusted_proxies" => Some(("trusted_proxies", "")),
            "sec.user_enumeration" => Some(("", "core.shareapi_allow_share_dialog_user_enumeration")),
            _ => None,
        },
        _ => None,
    };
    if ids == ["sec.https"] {
        p.nextcloud.overwrite_protocol = "https".into();
    }
    if ids == ["perf.memcache_local"] {
        // occ needs APCu too before config.php names it.
        p.kept.nextcloud_unset.retain(|k| k != "memcache.local");
        p.kept.leave_php_cli = false;
        s.cli = Some(vec!["extension".into(), "apc.enable_cli".into()]);
        s.limit = Some(ncm_core::settings::Limit::default());
        return vec![Fix::NextcloudConfig];
    }
    if let Some((system, app)) = one {
        p.kept.nextcloud_unset.retain(|k| k != system && k.strip_prefix("app:") != Some(app));
        let list = |v: &str| if v.is_empty() { Vec::new() } else { vec![v.to_string()] };
        s.limit = Some(ncm_core::settings::Limit { nextcloud: list(system), apps: list(app), ..Default::default() });
        return vec![Fix::SettingsNextcloud];
    }
    let fixes: Vec<Fix> = rated.iter().filter(|r| ids.contains(&r.finding.id)).filter_map(|r| r.fix).collect();
    for fix in &fixes {
        match fix {
            Fix::PhpCli => p.kept.leave_php_cli = false,
            Fix::ApacheConf | Fix::NginxConf => p.kept.leave_web_conf = false,
            Fix::Sysctl => p.kept.leave_sysctl = false,
            Fix::CronTask => p.kept.leave_cron = false,
            Fix::DbConfig | Fix::RedisConfig => p.kept.leave_containers = false,
            _ => {}
        }
    }
    fixes
}

/// Computes a plan for findings or for the whole profile.
pub fn plan(app: &App, id: &str, request: &PlanRequest, user: &str) -> Result<Plan, ApiError> {
    let mut record = app.store.read(|s| s.instances.get(id).cloned()).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
    if !record.adopted {
        return Err(ApiError::new("not-adopted", "error-not-adopted"));
    }
    // Checked by an older version, which did not read all ini files of PHP's
    // command line: a preview would not name what it replaces.
    if record.kind == InstanceKind::Native && record.observed.as_ref().is_some_and(|o| o.php_cli_files.is_none()) {
        check(app, id, false)?;
        record = app.store.read(|s| s.instances.get(id).cloned()).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
    }
    let observed = record.observed.clone().ok_or_else(|| ApiError::new("not-checked", "error-not-checked"))?;
    let facts = app.store.read(|s| s.system.clone());
    let mut profile =
        request.profile.clone().or_else(|| record.profile.clone()).ok_or_else(|| ApiError::new("no-profile", "error-no-profile"))?;
    if let Some(p) = &request.profile {
        let v = crate::server::target_validation(p, record.profile.as_ref(), &facts);
        if !v.ok {
            return Err(ApiError::new("invalid-profile", "error-invalid-profile"));
        }
    }
    let facts = zone_facts(&facts, &profile, &observed);
    let mut surroundings = surroundings(app, &record, &observed, &profile);
    // A single improvement changes only its own values.
    if !request.only.is_empty() {
        let stored = record.profile.clone().unwrap_or_else(|| profile.clone());
        surroundings.limit = Some(ncm_core::settings::limit(&request.only, &stored));
    }
    // Never treat a container of the user's own as the manager's.
    if surroundings.redis_foreign {
        ncm_core::adopt::own_redis(&mut profile, &observed);
    }
    // A value that lives in a part left as found (the database's settings,
    // the DSM task, PHP's command line): changing it hands the part over.
    let mut saved = request.profile.clone();
    if let Some(saved) = saved.as_mut().filter(|_| !request.areas.is_empty()) {
        let recommended = recommended_profile(&record, &observed, &facts);
        let states = ncm_core::settings::states(&observed, &profile, &recommended, &facts, &BTreeMap::new(), &BTreeMap::new());
        let pending: Vec<&str> = states
            .iter()
            .filter(|s| !s.applied && request.areas.contains(&s.area) && (request.only.is_empty() || request.only.contains(&s.key)))
            .map(|s| s.key.as_str())
            .collect();
        ncm_core::parts::unlock(&mut profile, &pending);
        // PHP's command line file takes a single value without the rest
        // becoming the manager's.
        // A part someone asks for comes with the recommended values, not with
        // those found.
        if request.only.iter().any(|k| k == "kept.leave_sysctl") {
            for d in ncm_core::parts::kernel(&observed, &recommended.kernel.values) {
                for p in [&mut profile, saved] {
                    p.kernel.values.insert(d.name.clone(), d.wanted.clone());
                }
            }
        }
        if request.only.iter().any(|k| k == "kept.leave_cron") {
            profile.cron.mail_on_error = recommended.cron.mail_on_error;
            saved.cron.mail_on_error = recommended.cron.mail_on_error;
        }
        let php_cli = saved.kept.leave_php_cli;
        ncm_core::parts::unlock(saved, &pending);
        saved.kept.leave_php_cli = php_cli;
        // Only what was asked for changes there.
        let asked: Vec<&str> = request.only.iter().map(String::as_str).collect();
        if !asked.is_empty() || php_cli {
            let keys = if asked.is_empty() { &pending } else { &asked };
            surroundings.cli = Some(ncm_core::parts::php_cli_keys(keys, &observed, &profile, &facts));
        }
    }
    // A check can ask for a part again whose values got lost.
    let asked = |key: &str| request.only.iter().any(|k| k == key);
    let mut rated = rules::check(&observed, &profile, &facts);
    limit_fixes(&mut rated, &profile, &surroundings);
    let native = profile.runtime.kind == ncm_api::RuntimeKind::Native;
    // What the new target changes against the stored one: a part outside
    // Nextcloud is planned only when its own values change.
    let stored = record.profile.clone().unwrap_or_else(|| profile.clone());
    let changed = |f: fn(&Profile) -> String| request.profile.is_none() || f(&stored) != f(&profile);
    let cli_changed = changed(|p| {
        format!(
            "{}|{}|{}|{}|{}|{}|{:?}",
            p.kept.leave_php_cli,
            p.php.cli_memory_limit,
            p.php.timezone,
            p.php.default_socket_timeout,
            p.php.apcu_enable_cli,
            p.php.opcache_enable_cli,
            p.expert.php_ini
        )
    }) || (!request.only.is_empty() && surroundings.cli.as_ref().is_some_and(|k| !k.is_empty()));
    let fixes: Vec<Fix> = if !request.areas.is_empty() {
        let mut list = Vec::new();
        for area in &request.areas {
            match area {
                SettingsArea::Php if native => {
                    list.push(Fix::SettingsPhp);
                    if cli_changed {
                        list.push(Fix::PhpCli);
                    }
                    // One time zone for the database container too (it
                    // restarts only when its files change).
                    if profile.database.kind == ncm_api::DatabaseKind::MariadbContainer && surroundings.project_managed {
                        list.push(Fix::DbConfig);
                    }
                }
                SettingsArea::Php => {}
                SettingsArea::Nextcloud => list.push(Fix::SettingsNextcloud),
                SettingsArea::BackgroundJobs => list.extend([Fix::SettingsNextcloud, Fix::CronTask]),
                SettingsArea::Redis if native => {
                    list.extend([Fix::RedisSwitch, Fix::SettingsPhp]);
                    if cli_changed || changed(|p| format!("{:?}", p.cache.kind)) {
                        list.push(Fix::PhpCli);
                    }
                }
                SettingsArea::Redis => list.push(Fix::RedisSwitch),
                SettingsArea::Database => list.push(Fix::DbConfig),
                SettingsArea::System => {
                    if cli_changed {
                        list.push(Fix::PhpCli);
                    }
                    if asked("kept.leave_sysctl") || changed(|p| format!("{}|{:?}", p.kept.leave_sysctl, p.kernel.values)) {
                        list.push(Fix::Sysctl);
                    }
                    if changed(|p| p.web.hsts.to_string()) {
                        list.push(Fix::WebService);
                    }
                    if changed(|p| format!("{}|{:?}", p.kept.leave_containers, p.database)) {
                        list.extend([Fix::DbConfig, Fix::RedisConfig]);
                    }
                    if asked("kept.leave_web_conf") || changed(|p| format!("{}|{:?}", p.kept.leave_web_conf, p.web)) {
                        list.push(if profile.runtime.web_server == WebServer::Nginx { Fix::NginxConf } else { Fix::ApacheConf });
                    }
                }
            }
        }
        list
    } else if request.findings.iter().any(|f| f == "*") {
        // Bring everything to the profile, whether a check complained or not.
        let mut all = vec![
            Fix::PhpProfile,
            Fix::PhpCli,
            Fix::Sysctl,
            Fix::NextcloudConfig,
            Fix::CronTask,
            Fix::Permissions,
            Fix::DbConfig,
            Fix::RedisConfig,
        ];
        all.push(if profile.runtime.web_server == WebServer::Nginx { Fix::NginxConf } else { Fix::ApacheConf });
        all
    } else if request.findings.is_empty() {
        rated.iter().filter_map(|r| r.fix).collect()
    } else {
        asked_fixes(&rated, &request.findings, &mut profile, &mut surroundings)
    };
    let plan_id = jobs::new_id("plan");
    // The user's own Redis or database, only where a finding or a setting
    // of the page was asked for.
    let mut own = own_service::values_of(&record.findings, &request.findings);
    let own_database = observed.own_database.as_ref().is_some_and(|d| d.problem.is_none())
        && !surroundings.project_managed
        && profile.database.kind != ncm_api::DatabaseKind::Mariadb10Package;
    let mut fixes = fixes;
    if own_database && request.areas.contains(&SettingsArea::Database) {
        let recommended = recommended_profile(&record, &observed, &facts);
        let states = ncm_core::settings::states(&observed, &profile, &recommended, &facts, &BTreeMap::new(), &BTreeMap::new());
        let values: own_service::Values = states
            .iter()
            .filter(|s| s.area == SettingsArea::Database && !s.applied && (request.only.is_empty() || request.only.contains(&s.key)))
            .filter_map(|s| ncm_core::guides::for_setting(&s.key, &s.target))
            .flat_map(|g| own_service::parse_lines(&g.snippets.first().map(|x| x.text.clone()).unwrap_or_default()))
            .collect();
        fixes.retain(|f| *f != Fix::DbConfig);
        if !values.is_empty() {
            own.insert("database", (OwnKind::Database, values));
        }
    }
    let (mut steps, warnings) = if request.own_php_profile {
        // A profile of its own: a copy for this installation only, no value
        // changes; later changes then leave other websites alone.
        let name = own_profile_name(&record.name);
        let step = plan::own_php_profile(&surroundings, &name, &plan_id)
            .ok_or_else(|| ApiError::new("no-web-service", "plan-nginx-service-missing"))?;
        (vec![step], Vec::new())
    } else {
        plan::build(&fixes, &profile, &observed, &facts, &record.reference(), &surroundings, &plan_id)
    };
    for (kind, values) in own.into_values() {
        if let Some(step) = own_step(app, &record, &observed, kind, values, &plan_id, steps.len())? {
            steps.push(step);
        }
    }
    // A newer image only when asked for by name: it restarts the service.
    for (service, finding) in [(ncm_api::ServiceKind::Database, "upd.database_image"), (ncm_api::ServiceKind::Cache, "upd.cache_image")] {
        if !request.findings.iter().any(|f| f == finding) {
            continue;
        }
        if let Some(update) = observed.service_updates.iter().find(|u| u.service == service && u.problem.is_none()) {
            let new = service_steps(app, &record, &observed, &profile, update, &plan_id, steps.len())?;
            steps.extend(new);
        }
    }
    // Every change goes through the root helper: always ask for the password.
    let needs_step_up = true;
    let maintenance = steps.iter().any(|s| {
        matches!(
            &s.request,
            Request::WebStation { call: ncm_core::protocol::WebStation::PhpProfile { .. }, .. } | Request::Permissions { .. }
        ) || s.change.title == "change-db-restart"
            || s.change.title == "change-redis-restart"
            || s.change.title.starts_with("change-own-")
            || s.change.title == "change-service-image"
            || s.change.title.starts_with("change-nc-cache")
    });
    let result = Plan {
        id: plan_id.clone(),
        instance: id.into(),
        created_at: ncm_core::now(),
        changes: steps.iter().map(|s| s.change.clone()).collect(),
        warnings,
        needs_step_up,
        maintenance,
    };
    let stored = StoredPlan { plan: result.clone(), steps, user: user.into(), profile: saved };
    if let Ok(bytes) = serde_json::to_vec(&stored) {
        let _ = crate::state::write_atomic(&app.paths.plans().join(format!("{plan_id}.json")), &bytes, 0o600);
    }
    app.plans.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(plan_id, stored);
    Ok(result)
}

/// The step that puts values into a service the user runs. The helper says
/// what would change, and later changes exactly that.
fn own_step(
    app: &App,
    record: &InstanceRecord,
    o: &Observed,
    kind: OwnKind,
    values: own_service::Values,
    plan_id: &str,
    index: usize,
) -> Result<Option<Step>, ApiError> {
    let Some(used) = own_service::used(kind, &o.system_config, &record.name, &record.container) else { return Ok(None) };
    let answer = app.ask(&Request::OwnServicePreview { kind, used: used.clone(), values: values.clone() }).map_err(|e| helper_error(&e))?;
    let change: ncm_core::protocol::OwnChange = serde_json::from_value(answer).map_err(|_| ApiError::new("helper", "error-helper"))?;
    if change.diff.is_empty() {
        return Ok(None);
    }
    let title = if kind == OwnKind::Redis { "change-own-redis" } else { "change-own-database" };
    Ok(Some(Step {
        change: ncm_api::Change {
            id: format!("{plan_id}-{}", index + 1),
            title: title.into(),
            args: [("container".to_string(), change.container)].into(),
            target: change.file,
            diff: change.diff,
            values: Vec::new(),
        },
        request: Request::OwnServiceApply { kind, used, values, digest: change.digest, backup: plan_id.to_string() },
    }))
}

/// What Docker Hub says about an official image, asked again after half a
/// day, or sooner for names not asked for yet. Without an answer the old
/// one stays, and the next try waits.
fn hub_tags(app: &App, repo: ncm_core::images::Repo, names: Vec<String>) -> Vec<ncm_core::images::HubTag> {
    let now = ncm_core::now();
    let stored = app.store.read(|s| s.image_tags.get(repo.name()).cloned()).unwrap_or_default();
    let missing = names.iter().any(|n| !stored.names.contains(n));
    let age = now.saturating_sub(stored.fetched_at);
    if age < 12 * 3600 && !(missing && age > 600) {
        return stored.tags;
    }
    let mut asked = stored.names.clone();
    asked.extend(names.into_iter().filter(|n| !stored.names.contains(n)));
    // Only the newest names; old ones drop out.
    let keep = asked.len().saturating_sub(6);
    asked.drain(..keep);
    let answer = app.ask(&Request::ImageTags { repo, names: asked.clone() });
    let fresh = answer.ok().and_then(|v| serde_json::from_value::<Vec<ncm_core::images::HubTag>>(v).ok());
    let entry = match fresh {
        Some(tags) => crate::state::StoredTags { fetched_at: now, names: asked, tags },
        None => crate::state::StoredTags { fetched_at: now, ..stored },
    };
    let tags = entry.tags.clone();
    app.store.write(|s| {
        s.image_tags.insert(repo.name().into(), entry);
    });
    tags
}

/// Newer images for an installation's database and Redis, up to what the
/// given Nextcloud version recommends.
pub fn service_updates(app: &App, o: &Observed, nextcloud_major: Option<u32>) -> Vec<ncm_api::ServiceUpdate> {
    use ncm_core::images;
    let mut out = Vec::new();
    for image in &o.service_images {
        let version = match image.service {
            ncm_api::ServiceKind::Database => o.database.as_ref().and_then(|d| d.version.clone()),
            ncm_api::ServiceKind::Cache => o.redis.as_ref().and_then(|r| r.version.clone()),
        };
        let Some(running) = version.as_deref().and_then(images::version) else { continue };
        let Some((repo, tag)) = images::parse_ref(&image.image) else { continue };
        let fits = matches!(
            (image.service, repo),
            (ncm_api::ServiceKind::Database, images::Repo::Mariadb) | (ncm_api::ServiceKind::Cache, images::Repo::Redis)
        );
        if !fits {
            continue;
        }
        let tags = hub_tags(app, repo, images::wanted_names(repo, &tag, running, nextcloud_major));
        let Some(t) = images::target(&image.image, running, nextcloud_major, &tags) else { continue };
        let problem =
            image.problem.clone().or_else(|| (t.major && !image.auto_upgrade).then(|| "service-problem-auto-upgrade".to_string()));
        out.push(ncm_api::ServiceUpdate {
            service: image.service,
            container: image.container.clone(),
            from: images::show(running),
            to: images::show(t.to),
            image: t.image,
            pull_only: t.pull_only,
            major: t.major,
            problem,
        });
    }
    out
}

/// The steps for a newer image: a backup of the database first where its
/// files are upgraded, then the image. The helper says what changes.
fn service_steps(
    app: &App,
    record: &InstanceRecord,
    o: &Observed,
    profile: &Profile,
    update: &ncm_api::ServiceUpdate,
    plan_id: &str,
    index: usize,
) -> Result<Vec<Step>, ApiError> {
    let kind = if update.service == ncm_api::ServiceKind::Cache { OwnKind::Redis } else { OwnKind::Database };
    let used = own_service::used(kind, &o.system_config, &record.name, &record.container)
        .ok_or_else(|| ApiError::new("own-problem-missing", "error-own-problem-missing"))?;
    let answer =
        app.ask(&Request::ServicePreview { kind, used: used.clone(), image: update.image.clone() }).map_err(|e| helper_error(&e))?;
    let change: ncm_core::protocol::OwnChange = serde_json::from_value(answer).map_err(|_| ApiError::new("helper", "error-helper"))?;
    let mut steps = Vec::new();
    if update.major {
        steps.push(Step {
            change: ncm_api::Change {
                id: format!("{plan_id}-{}", index + 1),
                title: "change-service-backup".into(),
                args: [("container".to_string(), change.container.clone())].into(),
                target: profile.paths.backups.clone(),
                diff: String::new(),
                values: Vec::new(),
            },
            request: Request::DumpDatabase { instance: record.reference(), target_dir: profile.paths.backups.clone() },
        });
    }
    let args = [
        ("container", change.container.clone()),
        ("from", update.from.clone()),
        ("to", update.to.clone()),
        ("image", update.image.clone()),
    ];
    steps.push(Step {
        change: ncm_api::Change {
            id: format!("{plan_id}-{}", index + steps.len() + 1),
            title: "change-service-image".into(),
            args: args.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect(),
            target: change.file,
            diff: change.diff,
            values: Vec::new(),
        },
        request: Request::ServiceApply {
            kind,
            used,
            image: update.image.clone(),
            digest: change.digest,
            backup: plan_id.to_string(),
            undo: !update.major,
        },
    });
    Ok(steps)
}

/// Name of a PHP profile of its own for an installation: `NC-` and its
/// name, as for installations the manager sets up.
fn own_profile_name(instance: &str) -> String {
    let clean: String = instance.chars().filter(|c| c.is_ascii_alphanumeric() || "_.-".contains(*c)).take(56).collect();
    format!("NC-{}", if clean.is_empty() { "nextcloud" } else { &clean })
}

pub fn stored_plan(app: &App, id: &str) -> Option<StoredPlan> {
    if let Some(p) = app.plans.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(id) {
        return Some(p.clone());
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    serde_json::from_slice(&std::fs::read(app.paths.plans().join(format!("{id}.json"))).ok()?).ok()
}

/// Runs a job's steps.
pub fn run_job(run: &Run) -> Outcome {
    match run.spec.clone() {
        Spec::Discover { roots } => discover(run, &roots),
        Spec::Check { instance, deep } => {
            run.set_steps(vec![step(if deep { "step-check-deep" } else { "step-check" })]);
            run.start_step(0);
            match check(&run.app, &instance, deep) {
                Ok(f) => {
                    crate::drift::seen(&run.app, &instance);
                    run.end_step(0, StepState::Done, &format!("{} findings", f.len()));
                    Ok(Some(json!({ "findings": f.len() })))
                }
                Err(e) => {
                    run.end_step(0, StepState::Failed, &e.args.get("detail").cloned().unwrap_or_default());
                    Err(e)
                }
            }
        }
        Spec::Apply { instance, plan } => apply(run, &instance, &plan),
        Spec::Restore { instance, backup } => {
            run.set_steps(vec![step("step-restore"), step("step-check")]);
            exec_steps(run, &[Request::Restore { backup: backup.clone() }], 0)?;
            run.app.store.write(|s| {
                if let Some(r) = s.instances.get_mut(&instance)
                    && let Some(old) = r.profile_history.remove(&backup)
                {
                    r.profile = Some(old);
                }
            });
            recheck(run, &instance, 1);
            Ok(Some(json!({ "backup": backup })))
        }
        Spec::Update { instance, request } => update(run, &instance, &request),
        Spec::Install { request } => install(run, &request),
        Spec::Diagnostics => {
            run.set_steps(vec![step("step-diagnostics")]);
            run.start_step(0);
            match run.app.ask(&Request::Diagnostics) {
                Ok(v) => {
                    run.end_step(0, StepState::Done, v.get("log").and_then(Value::as_str).unwrap_or_default());
                    Ok(Some(v))
                }
                Err(e) => {
                    run.end_step(0, StepState::Failed, &e.log());
                    Err(helper_error(&e))
                }
            }
        }
        Spec::Drift => crate::drift::run(run),
        Spec::MoveExport { instance, target_dir, passphrase, final_state } => {
            move_export(run, &instance, &target_dir, &passphrase, final_state)
        }
        Spec::ConfigBackup { instance } => config_backup(run, &instance),
        Spec::LogClear { instance, backup } => {
            run.set_steps(vec![step("step-log-clear"), step("step-check")]);
            let record =
                run.app.store.read(|s| s.instances.get(&instance).cloned()).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
            let done = exec_steps(run, &[Request::LogClear { instance: record.reference(), backup }], 0)?.pop();
            recheck(run, &instance, 1);
            Ok(done)
        }
        Spec::MoveDiscard { instance } => move_discard(run, &instance),
        Spec::MoveDiscardUnfinished { import } => move_discard_unfinished(run, &import),
        Spec::MoveInspect { dir, passphrase, path_map } => move_inspect(run, &dir, &passphrase, &path_map),
        Spec::MoveFetch { source, instance, name, target_dir } => move_fetch(run, &source, &instance, &name, &target_dir),
        Spec::MoveImport { dir, passphrase, path_map, database_root_password } => {
            move_import(run, &dir, &passphrase, &path_map, &database_root_password)
        }
    }
}

/// Writes a move package. A trial leaves the installation running and
/// unchanged; the final state switches maintenance mode on and the
/// background job tasks off first, and the installation counts as moved.
fn move_export(run: &Run, instance: &str, target_dir: &str, passphrase: &str, final_state: bool) -> Outcome {
    // A resumed job has no passphrase: it is never stored.
    if passphrase.is_empty() {
        return Err(ApiError::new("move-passphrase-missing", "error-move-passphrase-missing"));
    }
    run.set_steps(vec![step("step-move-package")]);
    write_package(run, instance, target_dir, &Key::Passphrase(passphrase), final_state)
}

/// What a package is encrypted with.
enum Key<'a> {
    Passphrase(&'a str),
    Recipient(&'a str),
}

/// Writes a package as the job's first step and keeps it in the list.
fn write_package(run: &Run, instance: &str, target_dir: &str, key: &Key<'_>, final_state: bool) -> Outcome {
    let record = run.app.store.read(|s| s.instances.get(instance).cloned()).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
    if !matches!(record.kind, InstanceKind::Native | InstanceKind::Docker) {
        return Err(ApiError::new("move-native-only", "error-move-native-only"));
    }
    let project = record
        .profile
        .as_ref()
        .map(|p| p.paths.project.clone())
        .filter(|p| ncm_core::protocol::valid_project(p) && record.surroundings.project_managed)
        .unwrap_or_default();
    let mut profile = record.profile.clone();
    // nginx rules belong to one service: if the manager wrote them, there
    // are no rules of the user's own to point out on the new NAS.
    if let Some(p) = &mut profile
        && p.runtime.web_server == WebServer::Nginx
        && record.observed.as_ref().is_some_and(|o| o.nginx_user_conf_managed)
    {
        p.kept.leave_web_conf = false;
    }
    let request = Request::MoveExport {
        instance: record.reference(),
        target_dir: target_dir.to_string(),
        passphrase: if let Key::Passphrase(p) = key { p.to_string() } else { String::new() },
        recipient: if let Key::Recipient(r) = key { r.to_string() } else { String::new() },
        kind: if final_state { ncm_core::movepkg::PackageKind::Final } else { ncm_core::movepkg::PackageKind::Trial },
        project,
        profile: profile.map(Box::new),
    };
    let answer = exec_steps(run, &[request], 0)?.pop().unwrap_or(Value::Null);
    let dir = answer.get("dir").and_then(Value::as_str).unwrap_or_default().to_string();
    let name = answer.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
    if !ncm_core::movepkg::valid_package_dir(&dir) {
        return Err(ApiError::new("helper-protocol", "error-helper-protocol"));
    }
    let created_at = answer.pointer("/manifest/created_at").and_then(Value::as_u64).unwrap_or_else(ncm_core::now);
    run.app.store.write(|s| {
        s.move_packages.push(crate::state::StoredMovePackage {
            instance: instance.to_string(),
            name: name.clone(),
            dir: dir.clone(),
            created_at,
            scheduled: matches!(key, Key::Recipient(_)),
        });
        if final_state && let Some(r) = s.instances.get_mut(instance) {
            r.moved_at = Some(created_at);
        }
    });
    Ok(Some(json!({
        "dir": dir,
        "name": name,
        "program": answer.get("program").cloned().unwrap_or(Value::Null),
        "inventory": answer.get("inventory").cloned().unwrap_or(Value::Null),
        "size": answer.get("manifest").and_then(|m| m.get("files")).and_then(Value::as_array).map_or(0, |f| f.iter().filter_map(|x| x.get("size").and_then(Value::as_u64)).sum::<u64>()),
    })))
}

/// Opens and checks a move package and compares it with this NAS. The
/// result holds no secret: names of secrets at most.
/// The inspection with the old NAS's folders moved to where they are here.
fn moved_inspection(i: ncm_api::MoveInspection, map: &ncm_core::movepkg::PathMap) -> Result<ncm_api::MoveInspection, ApiError> {
    if map.is_empty() {
        return Ok(i);
    }
    let text = serde_json::to_string(&i).map_err(|_| ApiError::new("internal", "error-generic"))?;
    serde_json::from_str(&ncm_core::movepkg::map_paths(&text, map))
        .map_err(|_| ApiError::new("move-path-map-invalid", "error-move-path-map-invalid"))
}

/// The installations a package must not collide with: not a trial or a
/// final state that stopped halfway, which a newer package replaces, but an
/// imported installation that is in use by now.
fn other_installations(app: &App) -> Vec<ncm_core::movepkg::Known> {
    app.store.read(|s| {
        s.instances
            .values()
            .filter(|r| {
                // A search may have entered an import that stopped halfway.
                let halfway = r.observed.as_ref().is_none_or(|o| o.maintenance || !o.installed);
                let replaceable = s.move_trials.contains(&r.path) || halfway;
                !(s.move_imported.contains(&r.path) && !s.move_finals.contains(&r.path) && replaceable)
            })
            .map(|r| ncm_core::movepkg::Known {
                webroot: r.path.clone(),
                hostname: r.profile.as_ref().map(|p| p.hostname.clone()).unwrap_or_default(),
            })
            .collect()
    })
}

fn move_inspect(run: &Run, dir: &str, passphrase: &str, path_map: &ncm_core::movepkg::PathMap) -> Outcome {
    if passphrase.is_empty() {
        return Err(ApiError::new("move-passphrase-missing", "error-move-passphrase-missing"));
    }
    run.set_steps(vec![step("step-move-open"), step("step-move-compare")]);
    let answer = exec_steps(run, &[Request::MoveInspect { dir: dir.to_string(), passphrase: passphrase.to_string() }], 0)?
        .pop()
        .unwrap_or(Value::Null);
    let inspection: ncm_api::MoveInspection =
        serde_json::from_value(answer).map_err(|_| ApiError::new("helper-protocol", "error-helper-protocol"))?;
    let mut inspection = moved_inspection(inspection, path_map)?;
    run.start_step(1);
    let system = facts(&run.app);
    inspection.checks = ncm_core::movepkg::target_checks(&inspection, &system, &other_installations(&run.app));
    let problems = inspection.checks.iter().filter(|c| c.state == Severity::Critical).count();
    run.end_step(1, StepState::Done, &format!("{problems} problems"));
    serde_json::to_value(&inspection).map(Some).map_err(|_| ApiError::new("internal", "error-generic"))
}

/// Sets an installation up from a move package with the same folders: the
/// manager's secrets and containers, PHP, the program, `config.php`, the
/// database, Web Station's service and portal. A trial stays in
/// maintenance mode without a background job task; a final state goes
/// online. Running it again replaces only what an earlier import made.
fn move_import(run: &Run, dir: &str, passphrase: &str, path_map: &ncm_core::movepkg::PathMap, database_root_password: &str) -> Outcome {
    use ncm_core::protocol::MoveImportPart as Part;
    if passphrase.is_empty() {
        return Err(ApiError::new("move-passphrase-missing", "error-move-passphrase-missing"));
    }
    let app = &run.app;
    let part = |p: Part| Request::MoveImport {
        dir: dir.to_string(),
        passphrase: passphrase.to_string(),
        part: p,
        path_map: path_map.clone(),
        // Only the step that needs it gets it.
        database_root_password: if p == Part::Database { database_root_password.to_string() } else { String::new() },
    };
    let names = [
        "step-move-open",
        "step-move-data",
        "step-move-secrets",
        "step-move-containers",
        "step-move-php",
        "step-move-program",
        "step-move-config",
        "step-move-database",
        "step-web-service",
        "step-permissions-hardened",
        "step-move-online",
        "step-move-leftovers",
        "step-check-deep",
    ];
    run.set_steps(names.iter().map(|n| step(n)).collect());

    // 1. Open and check the package against this NAS.
    run.start_step(0);
    let answer = app.ask(&Request::MoveInspect { dir: dir.to_string(), passphrase: passphrase.to_string() }).map_err(|e| {
        run.end_step(0, StepState::Failed, &e.code());
        helper_error(&e)
    })?;
    let inspection: ncm_api::MoveInspection =
        serde_json::from_value(answer).map_err(|_| ApiError::new("helper-protocol", "error-helper-protocol"))?;
    let mut inspection = moved_inspection(inspection, path_map)?;
    let Some(mut p) = inspection.profile.clone().map(|b| *b) else {
        run.end_step(0, StepState::Failed, "no target");
        return Err(ApiError::new("move-no-profile", "error-move-no-profile"));
    };
    let system = facts(app);
    inspection.checks = ncm_core::movepkg::target_checks(&inspection, &system, &other_installations(app));
    let problems: Vec<String> = inspection.checks.iter().filter(|c| c.state == Severity::Critical).map(|c| c.key.clone()).collect();
    if !problems.is_empty() {
        run.end_step(0, StepState::Failed, &problems.join(", "));
        return Err(ApiError::new("move-not-ready", "error-move-not-ready").with("checks", problems.join(", ")));
    }
    let final_state = inspection.kind == "final";
    let docker = p.runtime.kind == RuntimeKind::Docker;
    if docker {
        // Containers are set up in another order.
        run.set_steps(DOCKER_IMPORT_STEPS.iter().map(|n| step(n)).collect());
    }
    run.end_step(0, StepState::Done, &format!("{} {}", inspection.kind, inspection.nextcloud_version));

    // 2. The data folder must be there; a final state must match.
    run.start_step(1);
    let data = app.ask(&part(Part::DataCheck)).map_err(|e| {
        run.end_step(1, StepState::Failed, &e.code());
        helper_error(&e)
    })?;
    let cmp: ncm_core::movepkg::DataComparison = serde_json::from_value(data).unwrap_or_default();
    if !cmp.present || !cmp.marker {
        run.end_step(1, StepState::Failed, "data folder missing");
        return Err(ApiError::new("move-data-missing", "error-move-data-missing").with("path", inspection.data.clone()));
    }
    let summary = format!(
        "{} of {} files, {} of {} bytes, {} folders missing, {} differ, {} of {} samples differ",
        cmp.files_found,
        cmp.files_expected,
        cmp.bytes_found,
        cmp.bytes_expected,
        cmp.folders_missing,
        cmp.folders_differ,
        cmp.samples_differ,
        cmp.samples
    );
    if final_state && !cmp.matches {
        run.end_step(1, StepState::Failed, &summary);
        return Err(ApiError::new("move-data-differs", "error-move-data-differs").with("detail", summary));
    }
    run.end_step(1, if cmp.matches { StepState::Done } else { StepState::Skipped }, &summary);
    // From here on the folder is this import's, also if it stops halfway.
    let own = if docker { p.paths.project.clone() } else { p.paths.webroot.clone() };
    app.store.write(|s| {
        if !s.move_imported.contains(&own) {
            s.move_imported.push(own);
        }
    });
    if docker {
        let id = import_containers(run, &p, inspection.app_port, final_state, &part)?;
        return Ok(Some(json!({ "instance": id, "final": final_state, "data_matches": cmp.matches })));
    }

    let instance = InstanceRef {
        kind: InstanceKind::Native,
        path: p.paths.webroot.clone(),
        container: String::new(),
        php: p.runtime.php_version.clone(),
    };
    let mut containers = Vec::new();
    // The manager's own project only: containers of a project of the user's
    // own are brought and started by the user (the database step waits for
    // them and needs their database empty).
    let own_project = !inspection.project_files.is_empty();
    if !own_project {
        containers.push(Request::Ping);
    }
    if own_project && !p.paths.project.is_empty() {
        containers.push(Request::EnsureFolder { path: p.paths.project.clone(), uid: 0, gid: 0, mode: 0o755 });
        containers.push(part(Part::Project));
        if p.database.kind == DatabaseKind::MariadbContainer {
            containers.push(Request::EnsureFolder {
                path: p.paths.database.clone(),
                uid: compose::MARIADB_UID,
                gid: compose::MARIADB_UID,
                mode: 0o700,
            });
        }
        if !p.paths.sockets.is_empty() {
            containers.push(Request::EnsureFolder { path: p.paths.sockets.clone(), uid: 0, gid: 0, mode: 0o755 });
            if p.database.kind == DatabaseKind::MariadbContainer {
                containers.push(Request::EnsureFolder {
                    path: format!("{}/mysqld", p.paths.sockets),
                    uid: compose::MARIADB_UID,
                    gid: compose::MARIADB_UID,
                    mode: 0o755,
                });
            }
            if p.cache.kind == CacheKind::RedisContainer {
                containers.push(Request::EnsureFolder {
                    path: format!("{}/redis", p.paths.sockets),
                    uid: compose::REDIS_UID,
                    gid: compose::REDIS_UID,
                    mode: 0o755,
                });
            }
        }
        // The containers mount the backup folder too: it must exist first.
        if !p.paths.backups.is_empty() {
            containers.push(Request::EnsureFolder { path: p.paths.backups.clone(), uid: 0, gid: 0, mode: 0o700 });
        }
        containers.push(Request::Compose { project: p.paths.project.clone(), action: ComposeAction::Up });
    } else if own_project && !p.paths.backups.is_empty() {
        containers.push(Request::EnsureFolder { path: p.paths.backups.clone(), uid: 0, gid: 0, mode: 0o700 });
    }
    let mut profile_uuid = String::new();
    let groups: Vec<(usize, Vec<Request>)> = vec![
        (2, vec![part(Part::Secrets)]),
        (3, containers),
        (4, vec![part(Part::PhpCli), part(Part::Blocks), Request::SysctlApply]),
        (5, vec![part(Part::Program)]),
        (6, vec![part(Part::Config)]),
        (7, vec![part(Part::Database)]),
    ];
    for (index, requests) in &groups {
        if *index == 4 {
            // The PHP profile first: the service gets exactly this one, and
            // the target follows the name it got here.
            run.start_step(4);
            let answer = app.ask(&part(Part::PhpProfile)).map_err(|e| {
                run.end_step(4, StepState::Failed, &format!("{}: {}", e.code(), e.log()));
                helper_error(&e)
            })?;
            profile_uuid = answer.get("uuid").and_then(Value::as_str).unwrap_or_default().to_string();
            if let Some(name) = answer.get("name").and_then(Value::as_str) {
                p.runtime.php_profile = name.to_string();
            }
        }
        run_group(run, *index, requests)?;
    }

    // Web access: only if the service is not there from an earlier import.
    run.start_step(8);
    let observed = app
        .ask(&Request::Observe { instance: instance.clone(), deep: false })
        .ok()
        .and_then(|v| serde_json::from_value::<Observed>(v).ok());
    let service_there = observed.as_ref().and_then(|o| o.web_service.as_ref().map(|w| w.id.clone()));
    let portal_there = observed.as_ref().is_some_and(|o| o.portal.is_some());
    let is_nginx = p.runtime.web_server == WebServer::Nginx;
    // A stopped earlier run may have made the service but not the portal.
    let web = match service_there {
        Some(service) if portal_there => Ok((service, false)),
        Some(service) => Ok((service, true)),
        None => app
            .ask(&Request::WebStation {
                call: WebStation::CreateService {
                    root: p.paths.webroot.clone(),
                    backend: if is_nginx { 0 } else { 2 },
                    php_profile: profile_uuid.clone(),
                    display_name: format!("Nextcloud {}", p.hostname),
                    timeout: p.web.timeout_seconds,
                },
                backup: "move-import".into(),
            })
            .map(|v| (v.get("id").and_then(Value::as_str).unwrap_or_default().to_string(), true)),
    }
    .and_then(|(service, portal)| {
        // The manager's rules before the address goes online: without them
        // nginx would serve folders Nextcloud keeps closed.
        if is_nginx {
            app.ask(&Request::WriteFile {
                file: ManagedFile::NginxUserConf { service: service.clone() },
                content: nginx::native_user_conf(&p, &format!("/run/php-fpm/php-{profile_uuid}.sock")),
                backup: "move-import".into(),
            })?;
        }
        if portal {
            app.ask(&Request::WebStation {
                call: WebStation::CreatePortal { service: service.clone(), fqdn: p.hostname.clone(), hsts: p.web.hsts },
                backup: "move-import".into(),
            })?;
        }
        Ok((service, portal))
    });
    match web {
        Ok((service, true)) => run.end_step(8, StepState::Done, &format!("service {service}")),
        Ok((_, false)) => run.end_step(8, StepState::Skipped, "service and portal there"),
        Err(e) => {
            run.end_step(8, StepState::Failed, &format!("{}: {}", e.code(), e.log()));
            return Err(helper_error(&e));
        }
    }
    if is_nginx {
        // The rules are the manager's from here on.
        p.kept.leave_web_conf = false;
    }
    run_group(
        run,
        9,
        &[
            Request::Permissions { instance: instance.clone(), mode: PermissionMode::Hardened },
            Request::RemoveEaDir { instance: instance.clone() },
        ],
    )?;

    // A trial stays in maintenance mode without background jobs; the final
    // state goes online with its task.
    let name = p.hostname.split('.').next().unwrap_or("nextcloud").to_string();
    let mut online = vec![occ(&instance, &["maintenance:mode", if final_state { "--off" } else { "--on" }])];
    if final_state {
        online.push(Request::CronTask {
            spec: CronSpec {
                name: config::cron::task_name(&name),
                user: config::cron::user(&p).into(),
                command: config::cron::command(&p, ""),
                interval_minutes: p.cron.interval_minutes,
                mail_on_error: p.cron.mail_on_error,
            },
        });
    }
    run_group(run, 10, &online)?;
    let leftovers = find_leftovers(run, 11, &part(Part::Leftovers));

    let id = adopt_imported(app, &instance, &name, &p, !final_state);
    let last = names.len() - 1;
    run.start_step(last);
    match check(app, &id, true) {
        Ok(f) => run.end_step(last, StepState::Done, &format!("{} findings", f.len())),
        Err(e) => run.end_step(last, StepState::Failed, &e.code),
    }
    Ok(Some(json!({ "instance": id, "final": final_state, "data_matches": cmp.matches, "leftovers": leftovers })))
}

/// Lists what still names folders of the old NAS. Nothing depends on it: if
/// it cannot be read, the import is still complete.
fn find_leftovers(run: &Run, index: usize, request: &Request) -> Value {
    run.start_step(index);
    match run.app.ask(request) {
        Ok(v) => {
            let n = |k: &str| v.get(k).and_then(Value::as_array).map_or(0, Vec::len);
            run.end_step(index, StepState::Done, &format!("{} external storages, {} settings", n("external"), n("settings")));
            v
        }
        Err(e) => {
            run.end_step(index, StepState::Skipped, &e.code());
            Value::Null
        }
    }
}

/// Trial imports that stopped before they were finished.
pub fn unfinished_imports(app: &App) -> Vec<ncm_api::MoveUnfinished> {
    // One that is running right now is not unfinished.
    let running = app
        .jobs
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .values()
        .any(|j| j.kind == "move-import" && matches!(j.state, ncm_api::JobState::Queued | ncm_api::JobState::Running));
    if running {
        return Vec::new();
    }
    let list: Vec<ncm_api::MoveUnfinished> =
        app.ask(&Request::MoveImports).ok().and_then(|v| serde_json::from_value(v.get("imports")?.clone()).ok()).unwrap_or_default();
    let finished = app.store.read(|s| s.move_trials.clone());
    list.into_iter().filter(|i| !finished.contains(&i.path)).collect()
}

/// Removes what a stopped import made. A search may have found its program
/// folder meanwhile: that entry goes too.
fn move_discard_unfinished(run: &Run, i: &ncm_api::MoveUnfinished) -> Outcome {
    let reference = InstanceRef { kind: i.kind, path: i.path.clone(), container: String::new(), php: i.php.clone() };
    run.set_steps(vec![step("step-move-discard")]);
    let answer = exec_steps(run, &[Request::MoveDiscard { instance: reference }], 0)?.pop().unwrap_or(Value::Null);
    let id = instance_id(i.kind, &i.path);
    run.app.store.write(|s| {
        s.instances.remove(&id);
        s.move_imported.retain(|p| *p != i.path);
        s.backup_plans.remove(&id);
    });
    Ok(Some(json!({ "removed": answer.get("removed").cloned().unwrap_or(Value::Null) })))
}

/// Removes a trial import and forgets the installation. The helper decides
/// from its own record what goes.
fn move_discard(run: &Run, instance: &str) -> Outcome {
    let app = &run.app;
    let record = app.store.read(|s| s.instances.get(instance).cloned()).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
    run.set_steps(vec![step("step-move-discard")]);
    let answer = exec_steps(run, &[Request::MoveDiscard { instance: record.reference() }], 0)?.pop().unwrap_or(Value::Null);
    app.store.write(|s| {
        s.instances.remove(instance);
        s.move_imported.retain(|p| *p != record.path);
        s.move_trials.retain(|p| *p != record.path);
        s.backup_plans.remove(instance);
    });
    Ok(Some(json!({ "removed": answer.get("removed").cloned().unwrap_or(Value::Null) })))
}

/// Registers an imported installation with the package's target.
fn adopt_imported(app: &App, instance: &InstanceRef, name: &str, p: &Profile, trial: bool) -> String {
    let id = instance_id(instance.kind, &instance.path);
    app.store.write(|s| {
        if !s.move_imported.contains(&instance.path) {
            s.move_imported.push(instance.path.clone());
        }
        s.move_trials.retain(|t| *t != instance.path);
        s.move_finals.retain(|t| *t != instance.path);
        if trial { &mut s.move_trials } else { &mut s.move_finals }.push(instance.path.clone());
        let record = s.instances.entry(id.clone()).or_insert_with(|| InstanceRecord {
            id: id.clone(),
            kind: instance.kind,
            name: name.to_string(),
            path: instance.path.clone(),
            container: instance.container.clone(),
            php: instance.php.clone(),
            adopted: true,
            profile: None,
            surroundings: Surroundings::default(),
            observed: None,
            findings: Vec::new(),
            checked_at: None,
            profile_history: Default::default(),
            recommended_seen: Default::default(),
            kept_choices: Default::default(),
            kept_known: true,
            target_before_save: None,
            moved_at: None,
            deep_seen: None,
            reported: None,
            checked_with: String::new(),
            log_seen: BTreeMap::new(),
        });
        record.adopted = true;
        record.container.clone_from(&instance.container);
        record.profile = Some(p.clone());
    });
    id
}

const DOCKER_IMPORT_STEPS: &[&str] = &[
    "step-move-open",
    "step-move-data",
    "step-move-secrets",
    "step-move-project",
    "step-move-image",
    "step-move-program",
    "step-move-config",
    "step-move-containers",
    "step-move-database",
    "step-move-app",
    "step-move-proxy",
    "step-move-online",
    "step-check-deep",
];

/// The rest of an import for a container installation. The app container
/// starts last: without program and database its image would install a new
/// Nextcloud, or update against an empty database.
fn import_containers(
    run: &Run,
    p: &Profile,
    port: u16,
    final_state: bool,
    part: &dyn Fn(ncm_core::protocol::MoveImportPart) -> Request,
) -> Result<String, ApiError> {
    use ncm_core::protocol::MoveImportPart as Part;
    let app = &run.app;
    let project = p.paths.project.clone();
    let compose_request = |action: ComposeAction| Request::Compose { project: project.clone(), action };
    let instance = InstanceRef {
        kind: InstanceKind::Docker,
        path: project.clone(),
        container: format!("{}-app", compose::project_name(p)),
        php: String::new(),
    };
    let mut folders = vec![
        Request::EnsureFolder { path: project.clone(), uid: 0, gid: 0, mode: 0o755 },
        part(Part::Project),
        // An earlier import's app must not write while its program and
        // database are replaced.
        compose_request(ComposeAction::Down),
        Request::EnsureFolder { path: p.paths.database.clone(), uid: compose::MARIADB_UID, gid: compose::MARIADB_UID, mode: 0o700 },
    ];
    if !p.paths.backups.is_empty() {
        folders.push(Request::EnsureFolder { path: p.paths.backups.clone(), uid: 0, gid: 0, mode: 0o700 });
    }
    run_group(run, 2, &[part(Part::Secrets)])?;
    run_group(run, 3, &folders)?;

    run.start_step(4);
    match app.ask(&part(Part::AppImage)) {
        Ok(v) => {
            let version = v.get("version").and_then(Value::as_str).unwrap_or_default();
            let newer = v.get("newer").and_then(Value::as_bool) == Some(true);
            run.end_step(4, StepState::Done, &format!("{version}{}", if newer { ", newer: updates at its first start" } else { "" }));
        }
        Err(e) => {
            run.end_step(4, StepState::Failed, &format!("{}: {}", e.code(), e.log()));
            return Err(helper_error(&e));
        }
    }
    for (index, requests) in [
        (5, vec![part(Part::Program)]),
        (6, vec![part(Part::Config)]),
        (7, vec![part(Part::Blocks), Request::SysctlApply, compose_request(ComposeAction::UpServices)]),
        (8, vec![part(Part::Database)]),
    ] {
        run_group(run, index, &requests)?;
    }

    // Now the app; a newer image updates Nextcloud before it answers.
    run.start_step(9);
    if let Err(e) = app.ask(&compose_request(ComposeAction::Up)) {
        run.end_step(9, StepState::Failed, &format!("{}: {}", e.code(), e.log()));
        return Err(helper_error(&e));
    }
    let mut version = None;
    for _ in 0..120 {
        if let Ok(v) = app.ask(&occ(&instance, &["status", "--output=json"]))
            && let Some(o) = v.get("output").and_then(Value::as_str)
            && o.contains("\"installed\":true")
            && !o.contains("\"needsDbUpgrade\":true")
        {
            version = Some(o.to_string());
            break;
        }
        if run.cancelled() {
            return Err(ApiError::new("job-cancelled", "error-job-cancelled"));
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    let Some(version) = version else {
        run.end_step(9, StepState::Failed, "no answer");
        return Err(ApiError::new("move-app-timeout", "error-move-app-timeout"));
    };
    run.end_step(9, StepState::Done, &version);

    // Maintenance mode before the address leads here.
    let name = p.hostname.split('.').next().unwrap_or("nextcloud").to_string();
    if !final_state && let Err(e) = app.ask(&occ(&instance, &["maintenance:mode", "--on"])) {
        run.start_step(10);
        run.end_step(10, StepState::Failed, &format!("{}: {}", e.code(), e.log()));
        return Err(helper_error(&e));
    }
    run_group(
        run,
        10,
        &[Request::WebStation {
            call: WebStation::ReverseProxy { fqdn: p.hostname.clone(), port, timeout: p.web.timeout_seconds, hsts: p.web.hsts },
            backup: "move-import".into(),
        }],
    )?;
    let online = if final_state {
        vec![
            occ(&instance, &["maintenance:mode", "--off"]),
            Request::CronTask {
                spec: CronSpec {
                    name: config::cron::task_name(&name),
                    user: config::cron::user(p).into(),
                    command: config::cron::command(p, &instance.container),
                    interval_minutes: p.cron.interval_minutes,
                    mail_on_error: p.cron.mail_on_error,
                },
            },
        ]
    } else {
        Vec::new()
    };
    run_group(run, 11, &online)?;
    let id = adopt_imported(app, &instance, &name, p, !final_state);
    run.start_step(12);
    match check(app, &id, true) {
        Ok(f) => run.end_step(12, StepState::Done, &format!("{} findings", f.len())),
        Err(e) => run.end_step(12, StepState::Failed, &e.code),
    }
    Ok(id)
}

/// Copies a package from a paired old NAS, piece by piece, into a folder of
/// the same name below `target_dir`. A stopped copy goes on where it
/// stopped: the helper appends only at the size a file has.
fn move_fetch(run: &Run, source: &str, instance: &str, name: &str, target_dir: &str) -> Outcome {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use ncm_core::movepkg;
    if !ncm_core::pairing::valid_remote_id(instance) || !movepkg::valid_dir_name(name) {
        return Err(ApiError::new("invalid", "error-invalid"));
    }
    let dir = format!("{target_dir}/{name}");
    if !movepkg::valid_package_dir(&dir) {
        return Err(ApiError::new("move-target-invalid", "error-move-target-invalid"));
    }
    let remote = crate::remote::Remote::open(&run.app, source)?;
    let files: Vec<&str> = std::iter::once(movepkg::MANIFEST).chain(movepkg::PARTS.iter().copied()).collect();
    let mut keys: Vec<ncm_api::JobStep> = files
        .iter()
        .map(|f| {
            let mut s = step("step-move-fetch");
            s.args.insert("file".into(), (*f).to_string());
            s
        })
        .collect();
    keys.push(step("step-move-fetch-check"));
    if run.job().map(|j| j.steps.len()) != Some(keys.len()) {
        run.set_steps(keys);
    }
    let sizes = |app: &App| -> serde_json::Map<String, Value> {
        app.ask(&Request::MovePackageInfo { dir: dir.clone() })
            .ok()
            .and_then(|v| v.get("sizes").and_then(Value::as_object).cloned())
            .unwrap_or_default()
    };
    let mut total = 0u64;
    for (i, file) in files.iter().enumerate() {
        if run.job().and_then(|j| j.steps.get(i).map(|s| s.state)) == Some(StepState::Done) {
            continue;
        }
        run.start_step(i);
        let mut offset = sizes(&run.app).get(*file).and_then(Value::as_u64).unwrap_or(0);
        loop {
            if run.cancelled() {
                return Err(ApiError::new("job-cancelled", "error-job-cancelled"));
            }
            let path = format!("/api/v1/instances/{instance}/move-packages/{name}/files/{file}?offset={offset}");
            let chunk: ncm_api::MoveChunk = match remote
                .json("GET", &path, None, 300)
                .and_then(|v| serde_json::from_value(v).map_err(|_| ApiError::new("move-source-protocol", "error-move-source-protocol")))
            {
                Ok(c) => c,
                Err(e) => {
                    run.end_step(i, StepState::Failed, &e.code);
                    return Err(e);
                }
            };
            let bytes = STANDARD.decode(&chunk.data).map_err(|_| ApiError::new("move-source-protocol", "error-move-source-protocol"))?;
            if chunk.offset != offset || bytes.len() as u64 > movepkg::MAX_CHUNK || (bytes.is_empty() && !chunk.eof) {
                return Err(ApiError::new("move-source-protocol", "error-move-source-protocol"));
            }
            for piece in bytes.chunks(usize::try_from(movepkg::MAX_WRITE).unwrap_or(1 << 20)) {
                let request =
                    Request::MovePackageWrite { dir: dir.clone(), file: (*file).to_string(), offset, data: STANDARD.encode(piece) };
                if let Err(e) = run.app.ask(&request) {
                    run.end_step(i, StepState::Failed, &format!("{}: {}", e.code(), e.log()));
                    return Err(helper_error(&e));
                }
                offset += piece.len() as u64;
            }
            if chunk.eof {
                break;
            }
        }
        total += offset;
        run.end_step(i, StepState::Done, &format!("{offset} bytes"));
    }
    let last = files.len();
    run.start_step(last);
    let info = run.app.ask(&Request::MovePackageInfo { dir: dir.clone() }).map_err(|e| helper_error(&e))?;
    if info.get("complete").and_then(Value::as_bool) != Some(true) {
        run.end_step(last, StepState::Failed, "incomplete");
        return Err(ApiError::new("move-part-changed", "error-move-part-changed"));
    }
    run.end_step(last, StepState::Done, "complete");
    let created_at = info.pointer("/manifest/created_at").and_then(Value::as_u64).unwrap_or_else(ncm_core::now);
    run.app.store.write(|s| {
        s.move_received.retain(|p| p.dir != dir);
        s.move_received.push(crate::state::StoredMovePackage {
            instance: format!("{source}:{instance}"),
            name: name.to_string(),
            dir: dir.clone(),
            created_at,
            scheduled: false,
        });
    });
    Ok(Some(json!({ "dir": dir, "bytes": total })))
}

/// Move packages as they are on disk now.
fn packages_on_disk(app: &App, stored: Vec<crate::state::StoredMovePackage>) -> Vec<ncm_api::MovePackage> {
    let mut list: Vec<ncm_api::MovePackage> = stored
        .into_iter()
        .map(|p| {
            let info = app.ask(&Request::MovePackageInfo { dir: p.dir.clone() }).ok();
            let manifest =
                info.as_ref().and_then(|v| serde_json::from_value::<ncm_core::movepkg::Manifest>(v.get("manifest")?.clone()).ok());
            ncm_api::MovePackage {
                name: p.name,
                dir: p.dir,
                created_at: p.created_at,
                scheduled: p.scheduled,
                public_key: manifest.as_ref().is_some_and(|m| m.public_key),
                kind: manifest
                    .as_ref()
                    .map_or("trial", |m| if m.kind == ncm_core::movepkg::PackageKind::Final { "final" } else { "trial" })
                    .into(),
                size: manifest.as_ref().map_or(0, ncm_core::movepkg::Manifest::size),
                nextcloud_version: manifest.as_ref().map(|m| m.nextcloud_version.clone()).unwrap_or_default(),
                exists: info.is_some(),
                complete: info.as_ref().and_then(|v| v.get("complete")).and_then(Value::as_bool).unwrap_or(false),
            }
        })
        .collect();
    list.sort_by_key(|p| std::cmp::Reverse(p.created_at));
    list
}

/// Packages fetched from another NAS.
pub fn received_packages(app: &App) -> Vec<ncm_api::MovePackage> {
    let stored = app.store.read(|s| s.move_received.clone());
    packages_on_disk(app, stored)
}

/// The move packages of an installation as they are on disk now.
pub fn move_packages(app: &App, instance: &str) -> Vec<ncm_api::MovePackage> {
    let stored: Vec<crate::state::StoredMovePackage> =
        app.store.read(|s| s.move_packages.iter().filter(|p| p.instance == instance).cloned().collect());
    packages_on_disk(app, stored)
}

fn discover(run: &Run, roots: &[String]) -> Outcome {
    let app = &run.app;
    run.set_steps(vec![step("step-facts"), step("step-discover")]);
    run.start_step(0);
    let facts = facts(app);
    run.end_step(0, StepState::Done, &format!("DSM {} · {} MB", facts.dsm_version, facts.memory_mb));
    run.start_step(1);
    let found = match app.ask(&Request::Discover { roots: roots.to_vec() }) {
        Ok(v) => serde_json::from_value::<Vec<crate::helper::discover::Found>>(v).unwrap_or_default(),
        Err(e) => {
            run.end_step(1, StepState::Failed, &e.log());
            return Err(helper_error(&e));
        }
    };
    let mut ids = Vec::new();
    app.store.write(|s| {
        for f in &found {
            let id = instance_id(f.instance.kind, &f.instance.path);
            let entry = s.instances.entry(id.clone()).or_insert_with(|| InstanceRecord {
                id: id.clone(),
                kind: f.instance.kind,
                name: f.name.clone(),
                path: f.instance.path.clone(),
                container: f.instance.container.clone(),
                php: f.instance.php.clone(),
                adopted: false,
                profile: None,
                surroundings: Surroundings::default(),
                observed: None,
                findings: Vec::new(),
                checked_at: None,
                profile_history: Default::default(),
                recommended_seen: Default::default(),
                kept_choices: Default::default(),
                kept_known: false,
                target_before_save: None,
                moved_at: None,
                deep_seen: None,
                reported: None,
                checked_with: String::new(),
                log_seen: BTreeMap::new(),
            });
            if !f.instance.php.is_empty() {
                entry.php.clone_from(&f.instance.php);
            }
            entry.container.clone_from(&f.instance.container);
            ids.push(id);
        }
    });
    run.end_step(1, StepState::Done, &format!("{} installations", found.len()));
    let mut steps: Vec<ncm_api::JobStep> = run.job().map(|j| j.steps).unwrap_or_default();
    for id in &ids {
        let mut s = step("step-check");
        s.args.insert("instance".into(), id.clone());
        steps.push(s);
    }
    run.set_steps(steps);
    for (n, id) in ids.iter().enumerate() {
        run.start_step(2 + n);
        match check(app, id, false) {
            Ok(f) => run.end_step(2 + n, StepState::Done, &format!("{} findings", f.len())),
            Err(e) => run.end_step(2 + n, StepState::Failed, &e.args.get("detail").cloned().unwrap_or(e.code)),
        }
    }
    Ok(Some(json!({ "instances": ids })))
}

/// Runs requests as steps starting at `first`; stops at the first failure.
fn exec_steps(run: &Run, requests: &[Request], first: usize) -> Result<Vec<Value>, ApiError> {
    let mut out = Vec::new();
    for (n, request) in requests.iter().enumerate() {
        let i = first + n;
        if run.cancelled() {
            return Err(ApiError::new("job-cancelled", "error-job-cancelled"));
        }
        let state = run.job().and_then(|j| j.steps.get(i).map(|s| s.state));
        if state == Some(StepState::Done) {
            out.push(Value::Null);
            continue;
        }
        run.start_step(i);
        match run.app.ask(request) {
            Ok(v) => {
                let log = v
                    .get("log")
                    .and_then(Value::as_str)
                    .or_else(|| v.get("output").and_then(Value::as_str))
                    .unwrap_or_default()
                    .to_string();
                run.end_step(i, StepState::Done, &log);
                out.push(v);
            }
            Err(e) => {
                run.end_step(i, StepState::Failed, &format!("{}: {}", e.code(), e.log()));
                return Err(helper_error(&e));
            }
        }
    }
    Ok(out)
}

fn recheck(run: &Run, instance: &str, index: usize) {
    run.start_step(index);
    match check(&run.app, instance, false) {
        Ok(f) => run.end_step(index, StepState::Done, &format!("{} findings", f.len())),
        Err(e) => run.end_step(index, StepState::Failed, &e.code),
    }
}

fn occ(i: &InstanceRef, args: &[&str]) -> Request {
    Request::Occ { instance: i.clone(), args: args.iter().map(|s| (*s).to_string()).collect() }
}

fn apply(run: &Run, instance: &str, plan_id: &str) -> Outcome {
    let stored = stored_plan(&run.app, plan_id).ok_or_else(|| ApiError::new("plan-missing", "error-plan-missing"))?;
    if stored.plan.created_at + 3600 < ncm_core::now() {
        return Err(ApiError::new("plan-expired", "error-plan-expired"));
    }
    let record = run.app.store.read(|s| s.instances.get(instance).cloned()).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
    let i = record.reference();
    let mut requests: Vec<Request> = Vec::new();
    let mut keys: Vec<ncm_api::JobStep> = Vec::new();
    if stored.steps.iter().any(|s| matches!(s.request, Request::Occ { .. })) {
        keys.push(step("step-backup-config"));
        requests.push(Request::BackupConfig { instance: i.clone(), backup: plan_id.to_string() });
    }
    // The command line settings come first: occ, maintenance mode included,
    // fails while APCu or Redis are missing there.
    let (first, rest): (Vec<&Step>, Vec<&Step>) = stored.steps.iter().partition(|s| s.change.title == "change-php-cli");
    let add = |list: &[&Step], keys: &mut Vec<ncm_api::JobStep>, requests: &mut Vec<Request>| {
        for Step { change, request } in list {
            let mut s = step(&change.title);
            s.args.insert("target".into(), change.target.clone());
            keys.push(s);
            requests.push(request.clone());
        }
    };
    add(&first, &mut keys, &mut requests);
    if stored.plan.maintenance {
        keys.push(step("step-maintenance-on"));
        requests.push(occ(&i, &["maintenance:mode", "--on"]));
    }
    add(&rest, &mut keys, &mut requests);
    if stored.plan.maintenance {
        keys.push(step("step-maintenance-off"));
        requests.push(occ(&i, &["maintenance:mode", "--off"]));
    }
    keys.push(step("step-check"));
    // Resuming keeps the states of done steps.
    let existing = run.job().map(|j| j.steps).unwrap_or_default();
    if existing.len() != keys.len() {
        run.set_steps(keys);
    }
    let result = exec_steps(run, &requests, 0);
    if result.is_err() && stored.plan.maintenance {
        // Never leave Nextcloud in maintenance mode after a failure.
        let _ = run.app.ask(&occ(&i, &["maintenance:mode", "--off"]));
    }
    result?;
    // The settings page's profile becomes the installation's profile; the
    // old one is kept for undo.
    if let Some(new) = stored.profile.clone() {
        run.app.store.write(|s| {
            if let Some(r) = s.instances.get_mut(instance) {
                // Applying the saved target: undo goes back to the target
                // before that save.
                let saved = r.profile.as_ref() == Some(&new);
                let old = if saved { r.target_before_save.clone().or_else(|| r.profile.clone()) } else { r.profile.clone() };
                r.profile = Some(new);
                if let Some(old) = old {
                    r.profile_history.insert(plan_id.to_string(), old);
                }
                while r.profile_history.len() > 20 {
                    let first = r.profile_history.keys().next().cloned().unwrap_or_default();
                    r.profile_history.remove(&first);
                }
            }
        });
    }
    // Changes of the PHP profile take effect when Web Station restarts PHP-FPM.
    recheck(run, instance, requests.len());
    Ok(Some(json!({ "backup": plan_id })))
}

fn update(run: &Run, instance: &str, request: &UpdateRequest) -> Outcome {
    let record = run.app.store.read(|s| s.instances.get(instance).cloned()).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
    if record.kind != InstanceKind::Native {
        return Err(ApiError::new("update-native-only", "error-update-native-only"));
    }
    let i = record.reference();
    let profile = record.profile.clone().unwrap_or_default();
    // The database and Redis first, with what this version recommends; the
    // next check offers what the new version recommends.
    let services = match (&record.observed, request.services) {
        (Some(o), true) => {
            let major = o.nextcloud_version.as_deref().and_then(ncm_core::versions::major);
            let mut list = Vec::new();
            for u in service_updates(&run.app, o, major).iter().filter(|u| u.problem.is_none()) {
                list.extend(service_steps(
                    &run.app,
                    &record,
                    o,
                    &profile,
                    u,
                    &format!("{}-svc", run.job().map(|j| j.id).unwrap_or_default()),
                    list.len(),
                )?);
            }
            list
        }
        _ => Vec::new(),
    };
    let mut keys = vec![step("step-maintenance-on")];
    let mut requests = vec![occ(&i, &["maintenance:mode", "--on"])];
    if request.backup_database {
        keys.push(step("step-backup-database"));
        requests.push(Request::DumpDatabase { instance: i.clone(), target_dir: profile.paths.backups.clone() });
    }
    for s in services.iter().filter(|s| !(request.backup_database && s.change.title == "change-service-backup")) {
        let mut k = step(&s.change.title);
        k.args.extend(s.change.args.clone());
        keys.push(k);
        requests.push(s.request.clone());
    }
    for (key, r) in [
        ("step-permissions-updater", Request::Permissions { instance: i.clone(), mode: PermissionMode::Updater }),
        ("step-updater", Request::Updater { instance: i.clone() }),
        ("step-upgrade", occ(&i, &["upgrade"])),
        ("step-db-indices", occ(&i, &["db:add-missing-indices"])),
        ("step-db-columns", occ(&i, &["db:add-missing-columns"])),
        ("step-db-keys", occ(&i, &["db:add-missing-primary-keys"])),
        ("step-repair", occ(&i, &["maintenance:repair", "--include-expensive"])),
        ("step-htaccess", occ(&i, &["maintenance:update:htaccess"])),
        ("step-eadir", Request::RemoveEaDir { instance: i.clone() }),
        ("step-permissions-hardened", Request::Permissions { instance: i.clone(), mode: PermissionMode::Hardened }),
        ("step-maintenance-off", occ(&i, &["maintenance:mode", "--off"])),
    ] {
        keys.push(step(key));
        requests.push(r);
    }
    keys.push(step("step-check-deep"));
    let existing = run.job().map(|j| j.steps).unwrap_or_default();
    if existing.len() != keys.len() {
        run.set_steps(keys);
    }
    let result = exec_steps(run, &requests, 0);
    if let Err(e) = result {
        // Tighten the permissions again and leave maintenance mode; the job
        // can be resumed at the failed step.
        let _ = run.app.ask(&Request::Permissions { instance: i.clone(), mode: PermissionMode::Hardened });
        let _ = run.app.ask(&occ(&i, &["maintenance:mode", "--off"]));
        return Err(e);
    }
    let last = requests.len();
    run.start_step(last);
    match check(&run.app, instance, true) {
        Ok(f) => run.end_step(last, StepState::Done, &format!("{} findings", f.len())),
        Err(e) => run.end_step(last, StepState::Failed, &e.code),
    }
    Ok(None)
}

/// Requests and step keys for a new installation.
fn install_steps(r: &InstallRequest, facts: &SystemFacts) -> Result<(Vec<ncm_api::JobStep>, Vec<Request>, InstanceRef), ApiError> {
    let p = &r.profile;
    let validation = ncm_core::validate::validate(p, facts);
    if !validation.ok {
        return Err(ApiError::new("invalid-profile", "error-invalid-profile"));
    }
    if p.hostname.is_empty() {
        return Err(ApiError::new("hostname-missing", "error-hostname-missing"));
    }
    let (http_uid, http_gid) = (1023, 1023);
    let mut keys = Vec::new();
    let mut reqs = Vec::new();
    let mut add = |key: &str, req: Request| {
        keys.push(step(key));
        reqs.push(req);
    };
    let native = p.runtime.kind == RuntimeKind::Native;
    let instance = InstanceRef {
        kind: if native { InstanceKind::Native } else { InstanceKind::Docker },
        path: if native { p.paths.webroot.clone() } else { p.paths.project.clone() },
        container: if native { String::new() } else { format!("{}-app", compose::project_name(p)) },
        php: p.runtime.php_version.clone(),
    };
    // The project folder first; writing its files marks it as the manager's.
    add("step-folder-project", Request::EnsureFolder { path: p.paths.project.clone(), uid: 0, gid: 0, mode: 0o755 });
    // Secrets
    for name in [config::secret::DB_ROOT, config::secret::DB_USER, config::secret::REDIS, config::secret::NC_INITIAL] {
        add("step-secrets", Request::EnsureSecret { name: name.into() });
    }
    // Database and Redis containers
    let project = p.paths.project.clone();
    let compose_text = if native { compose::native_services(p) } else { compose::docker_services(p, 18080) };
    add(
        "step-compose",
        Request::WriteFile { file: ManagedFile::Compose { project: project.clone() }, content: compose_text, backup: "install".into() },
    );
    let mut env = compose::env_file(p);
    if !native {
        // The image installs Nextcloud on its first start with these; the
        // password is replaced by the user's own right afterwards.
        env.push_str(&format!(
            "NEXTCLOUD_ADMIN_USER={}\nNEXTCLOUD_ADMIN_PASSWORD={}\n",
            r.admin_user,
            config::secret(config::secret::NC_INITIAL)
        ));
    }
    add(
        "step-compose",
        Request::WriteFile { file: ManagedFile::ComposeEnv { project: project.clone() }, content: env, backup: "install".into() },
    );
    let socket = native.then_some("/run/mysqld/mysqld.sock");
    add(
        "step-compose",
        Request::WriteFile {
            file: ManagedFile::MariadbCnf { project: project.clone() },
            content: mariadb::server_cnf(p, socket),
            backup: "install".into(),
        },
    );
    if p.cache.kind != CacheKind::ApcuOnly {
        add(
            "step-compose",
            Request::WriteFile {
                file: ManagedFile::RedisConf { project: project.clone() },
                content: redis::redis_conf(p, native.then_some("/run/redis")),
                backup: "install".into(),
            },
        );
    }
    // Further folders (the project carries the marker now)
    add("step-folder-backups", Request::EnsureFolder { path: p.paths.backups.clone(), uid: 0, gid: 0, mode: 0o700 });
    let data_owner = if native { (http_uid, http_gid) } else { (compose::WWW_DATA_UID, compose::WWW_DATA_UID) };
    add("step-folder-data", Request::EnsureFolder { path: p.paths.data.clone(), uid: data_owner.0, gid: data_owner.1, mode: 0o750 });
    if p.database.kind == DatabaseKind::MariadbContainer {
        add(
            "step-folder-database",
            // 0700: group 999 is DSM's `synopkgs`, which every package user is in.
            Request::EnsureFolder { path: p.paths.database.clone(), uid: compose::MARIADB_UID, gid: compose::MARIADB_UID, mode: 0o700 },
        );
    }
    if native {
        add("step-folder-sockets", Request::EnsureFolder { path: p.paths.sockets.clone(), uid: 0, gid: 0, mode: 0o755 });
        if p.database.kind == DatabaseKind::MariadbContainer {
            add(
                "step-folder-sockets",
                Request::EnsureFolder {
                    path: format!("{}/mysqld", p.paths.sockets),
                    uid: compose::MARIADB_UID,
                    gid: compose::MARIADB_UID,
                    mode: 0o755,
                },
            );
        }
        if p.cache.kind == CacheKind::RedisContainer {
            add(
                "step-folder-sockets",
                Request::EnsureFolder {
                    path: format!("{}/redis", p.paths.sockets),
                    uid: compose::REDIS_UID,
                    gid: compose::REDIS_UID,
                    mode: 0o755,
                },
            );
        }
    } else {
        add(
            "step-folder-webroot",
            Request::EnsureFolder { path: p.paths.webroot.clone(), uid: compose::WWW_DATA_UID, gid: compose::WWW_DATA_UID, mode: 0o750 },
        );
    }
    // Recreate: a resumed or repeated installation may bring changed configuration.
    add("step-containers", Request::Compose { project: project.clone(), action: ComposeAction::Restart });

    if native {
        let backend = facts
            .php_backends
            .get(&p.runtime.php_version)
            .copied()
            .ok_or_else(|| ApiError::new("php-missing", "error-php-missing").with("version", p.runtime.php_version.clone()))?;
        add(
            "step-php-profile",
            Request::WebStation {
                call: WebStation::PhpProfile {
                    profile: php::web_station_profile(p, facts, None, backend),
                    managed: Vec::new(),
                    keep: false,
                },
                backup: "install".into(),
            },
        );
        add(
            "step-php-cli",
            Request::WriteFile {
                file: ManagedFile::PhpCliIni { php: p.runtime.php_version.clone() },
                content: php::cli_ini(p),
                backup: "install".into(),
            },
        );
        add("step-download", Request::FetchNextcloud { webroot: p.paths.webroot.clone(), major: None });
        let db_host = format!("localhost:{}", php::mysql_socket(p));
        let initial = config::secret(config::secret::DB_USER);
        add(
            "step-nextcloud-install",
            Request::Occ {
                instance: instance.clone(),
                args: vec![
                    "maintenance:install".into(),
                    "--database=mysql".into(),
                    format!("--database-name={}", p.database.name),
                    format!("--database-host={db_host}"),
                    format!("--database-user={}", p.database.user),
                    format!("--database-pass={initial}"),
                    format!("--admin-user={}", r.admin_user),
                    format!("--admin-pass={}", crate::auth::random_token(24)),
                    format!("--data-dir={}", p.paths.data),
                ],
            },
        );
    }
    Ok((keys, reqs, instance))
}

fn install(run: &Run, r: &InstallRequest) -> Outcome {
    let app = &run.app;
    let facts = app.store.read(|s| s.system.clone());
    let p = r.profile.clone();
    let native = p.runtime.kind == RuntimeKind::Native;
    let (mut keys, requests, instance) = install_steps(r, &facts)?;
    // Steps after the first part need the service id and are added later.
    let later = [
        "step-admin-password",
        "step-web-service",
        "step-nextcloud-config",
        "step-cron",
        "step-tuning",
        "step-permissions-hardened",
        "step-check-deep",
    ];
    for k in later {
        keys.push(step(k));
    }
    let existing = run.job().map(|j| j.steps).unwrap_or_default();
    if existing.len() != keys.len() {
        run.set_steps(keys);
    }
    exec_steps(run, &requests, 0)?;
    let mut n = requests.len();
    let id = instance_id(instance.kind, &instance.path);
    let name = p.hostname.split('.').next().unwrap_or("nextcloud").to_string();

    // Docker: wait until the image has installed Nextcloud itself.
    if !native {
        let mut ready = false;
        for _ in 0..60 {
            if let Ok(v) = app.ask(&occ(&instance, &["status", "--output=json"]))
                && v.get("output").and_then(Value::as_str).is_some_and(|o| o.contains("\"installed\":true"))
            {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
        if !ready {
            return Err(ApiError::new("install-timeout", "error-install-timeout"));
        }
    }

    // Admin password: from the request; a resumed job has none.
    run.start_step(n);
    if r.admin_password.len() >= 10 {
        match app.ask(&Request::SetUserPassword {
            instance: instance.clone(),
            user: r.admin_user.clone(),
            password: r.admin_password.clone(),
        }) {
            Ok(_) => run.end_step(n, StepState::Done, ""),
            Err(e) => {
                run.end_step(n, StepState::Failed, &e.log());
                return Err(helper_error(&e));
            }
        }
    } else {
        run.end_step(n, StepState::Skipped, "no password: set one with the reset link in Nextcloud");
    }
    n += 1;

    // Web access
    run.start_step(n);
    let web = if native {
        web_access_native(app, &p, &instance)
    } else {
        app.ask(&Request::WebStation {
            call: WebStation::ReverseProxy { fqdn: p.hostname.clone(), port: 18080, timeout: p.web.timeout_seconds, hsts: p.web.hsts },
            backup: "install".into(),
        })
        .map(|_| String::new())
        .map_err(|e| helper_error(&e))
    };
    match web {
        Ok(log) => run.end_step(n, StepState::Done, &log),
        Err(e) => {
            run.end_step(n, StepState::Failed, &e.args.get("detail").cloned().unwrap_or_default());
            return Err(e);
        }
    }
    n += 1;

    // Register the installation, adopted with the profile.
    app.store.write(|s| {
        s.instances.insert(
            id.clone(),
            InstanceRecord {
                id: id.clone(),
                kind: instance.kind,
                name: name.clone(),
                path: instance.path.clone(),
                container: instance.container.clone(),
                php: instance.php.clone(),
                adopted: true,
                profile: Some(p.clone()),
                surroundings: Surroundings::default(),
                observed: None,
                findings: Vec::new(),
                checked_at: None,
                profile_history: Default::default(),
                recommended_seen: Default::default(),
                kept_choices: Default::default(),
                // A new installation has nothing to keep.
                kept_known: true,
                target_before_save: None,
                moved_at: None,
                deep_seen: None,
                reported: None,
                checked_with: String::new(),
                log_seen: BTreeMap::new(),
            },
        );
    });

    // Nextcloud settings, cron, tuning, permissions: as a plan of all fixes.
    let mut cfg: Vec<Request> =
        config::nextcloud::commands(&p).into_iter().map(|c| Request::Occ { instance: instance.clone(), args: c.args }).collect();
    if native && p.nextcloud.png_favicon {
        cfg.push(Request::SetFavicon { instance: instance.clone() });
    }
    run_group(run, n, &cfg)?;
    n += 1;
    let cron = CronSpec {
        name: config::cron::task_name(&name),
        user: config::cron::user(&p).into(),
        command: config::cron::command(&p, &instance.container),
        interval_minutes: p.cron.interval_minutes,
        mail_on_error: p.cron.mail_on_error,
    };
    run_group(run, n, &[Request::CronTask { spec: cron }])?;
    n += 1;
    let mut tuning = vec![
        Request::WriteBlock { file: BlockFile::Sysctl, body: config::sysctl::block(&p.kernel.values), backup: "install".into() },
        Request::SysctlApply,
    ];
    if native && p.runtime.web_server == WebServer::Apache {
        tuning.push(Request::WriteBlock { file: BlockFile::ApacheUserConf, body: apache::user_conf_block(&p), backup: "install".into() });
    }
    run_group(run, n, &tuning)?;
    n += 1;
    if native {
        run_group(
            run,
            n,
            &[
                Request::Permissions { instance: instance.clone(), mode: PermissionMode::Hardened },
                Request::RemoveEaDir { instance: instance.clone() },
            ],
        )?;
    } else {
        run.end_step(n, StepState::Skipped, "");
    }
    n += 1;
    run.start_step(n);
    match check(app, &id, true) {
        Ok(f) => run.end_step(n, StepState::Done, &format!("{} findings", f.len())),
        Err(e) => run.end_step(n, StepState::Failed, &e.code),
    }
    Ok(Some(json!({ "instance": id })))
}

/// Several requests shown as one step.
fn run_group(run: &Run, index: usize, requests: &[Request]) -> Result<(), ApiError> {
    if run.job().and_then(|j| j.steps.get(index).map(|s| s.state)) == Some(StepState::Done) {
        return Ok(());
    }
    run.start_step(index);
    let mut log = String::new();
    for r in requests {
        match run.app.ask(r) {
            Ok(v) => {
                if let Some(l) = v.get("log").and_then(Value::as_str) {
                    log.push_str(l);
                    log.push('\n');
                }
            }
            Err(e) => {
                run.end_step(index, StepState::Failed, &format!("{log}{}: {}", e.code(), e.log()));
                return Err(helper_error(&e));
            }
        }
    }
    run.end_step(index, StepState::Done, &log);
    Ok(())
}

/// Web Station service and portal for a native installation; nginx gets
/// the manager's rules before the portal goes online.
fn web_access_native(app: &App, p: &Profile, instance: &InstanceRef) -> Result<String, ApiError> {
    let backend = if p.runtime.web_server == WebServer::Nginx { 0 } else { 2 };
    let profile_uuid = app
        .ask(&Request::Observe { instance: instance.clone(), deep: false })
        .ok()
        .and_then(|v| serde_json::from_value::<Observed>(v).ok())
        .and_then(|o| o.web_service.and_then(|w| w.php_profile_uuid));
    let uuid = match profile_uuid {
        Some(u) => u,
        None => {
            // The service does not exist yet: find the profile by name.
            let facts = app.store.read(|s| s.system.clone());
            let backend_php = facts.php_backends.get(&p.runtime.php_version).copied().unwrap_or(13);
            let v = app
                .ask(&Request::WebStation {
                    call: WebStation::PhpProfile {
                        profile: php::web_station_profile(p, &facts, None, backend_php),
                        managed: Vec::new(),
                        keep: false,
                    },
                    backup: "install".into(),
                })
                .map_err(|e| helper_error(&e))?;
            v.get("uuid").and_then(Value::as_str).unwrap_or_default().to_string()
        }
    };
    let service = app
        .ask(&Request::WebStation {
            call: WebStation::CreateService {
                root: p.paths.webroot.clone(),
                backend,
                php_profile: uuid.clone(),
                display_name: format!("Nextcloud {}", p.hostname),
                timeout: p.web.timeout_seconds,
            },
            backup: "install".into(),
        })
        .map_err(|e| helper_error(&e))?;
    let service_id = service.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
    if backend == 0 {
        let socket = format!("/run/php-fpm/php-{uuid}.sock");
        app.ask(&Request::WriteFile {
            file: ManagedFile::NginxUserConf { service: service_id.clone() },
            content: nginx::native_user_conf(p, &socket),
            backup: "install".into(),
        })
        .map_err(|e| helper_error(&e))?;
    }
    app.ask(&Request::WebStation {
        call: WebStation::CreatePortal { service: service_id.clone(), fqdn: p.hostname.clone(), hsts: p.web.hsts },
        backup: "install".into(),
    })
    .map_err(|e| helper_error(&e))?;
    Ok(format!("service {service_id}"))
}

/// The hour of the day in DSM's time zone.
fn local_hour() -> u32 {
    std::process::Command::new("date")
        .arg("+%H")
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
        .unwrap_or_else(|| u32::try_from(ncm_core::now() / 3600 % 24).unwrap_or(0))
}

/// Installations whose regular backup is due.
pub fn due_backups(app: &App, now: u64, hour: u32) -> Vec<String> {
    app.store.read(|s| {
        s.backup_plans
            .iter()
            .filter(|(id, _)| s.instances.get(*id).is_some_and(|r| r.moved_at.is_none()))
            .filter(|(_, b)| b.plan.as_ref().is_some_and(|p| ncm_core::movepkg::backup_due(p, b.last_at, b.last_try, now, hour)))
            .map(|(id, _)| id.clone())
            .collect()
    })
}

/// Starts regular configuration backups that are due (in the background),
/// one at a time and never beside another job.
pub fn backup_loop(app: Arc<App>) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(300));
            let Some(id) = due_backups(&app, ncm_core::now(), local_hour()).into_iter().next() else { continue };
            let busy = app
                .jobs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .values()
                .any(|j| !j.state.finished() && j.state != ncm_api::JobState::Paused);
            if !busy {
                jobs::start(&app, Spec::ConfigBackup { instance: id }, "system");
            }
        }
    });
}

/// One regular backup, then the surplus ones of the plan are removed.
fn config_backup(run: &Run, instance: &str) -> Outcome {
    let app = &run.app;
    let note = |f: &dyn Fn(&mut ncm_api::BackupPlanState)| {
        app.store.write(|s| {
            if let Some(b) = s.backup_plans.get_mut(instance) {
                f(b);
            }
        });
    };
    note(&|b| b.last_try = Some(ncm_core::now()));
    let failed_before = app.store.read(|s| s.backup_plans.get(instance).is_some_and(|b| b.last_error.is_some()));
    let outcome = config_backup_steps(run, instance);
    match &outcome {
        Ok(_) => note(&|b| {
            b.last_at = Some(ncm_core::now());
            b.last_error = None;
        }),
        Err(e) => {
            note(&|b| b.last_error = Some(e.clone()));
            // Only the first failure in a row is worth a mail.
            if !failed_before {
                let name = app.store.read(|s| {
                    s.instances
                        .get(instance)
                        .map(|r| r.profile.as_ref().map(|p| p.hostname.clone()).filter(|h| !h.is_empty()).unwrap_or_else(|| r.name.clone()))
                });
                if let Some(name) = name.filter(|n| !n.is_empty()) {
                    let _ = app.ask(&Request::NotifyBackupFailed { name: name.clone() });
                    crate::push::tell(app, ncm_api::MessageKind::BackupFailed, vec![name], 0);
                }
            }
        }
    }
    outcome
}

fn config_backup_steps(run: &Run, instance: &str) -> Outcome {
    let app = &run.app;
    let plan = app
        .store
        .read(|s| s.backup_plans.get(instance).and_then(|b| b.plan.clone()))
        .ok_or_else(|| ApiError::new("backup-plan-missing", "error-backup-plan-missing"))?;
    if app.store.read(|s| s.instances.get(instance).is_some_and(|r| r.moved_at.is_some())) {
        return Err(ApiError::new("move-instance-moved", "error-move-instance-moved"));
    }
    run.set_steps(vec![step("step-move-package"), step("step-backup-surplus")]);
    let made = write_package(run, instance, &plan.target_dir, &Key::Recipient(&plan.recipient), false)?;
    // Only backups this plan made, and only after a new one is there.
    run.start_step(1);
    let stored: Vec<(String, u64, String)> = app.store.read(|s| {
        s.move_packages
            .iter()
            .filter(|p| p.instance == instance && p.scheduled)
            .map(|p| (p.name.clone(), p.created_at, p.dir.clone()))
            .collect()
    });
    let surplus = ncm_core::movepkg::backups_to_remove(stored.iter().map(|(n, at, _)| (n.clone(), *at)).collect(), plan.keep);
    let mut removed = 0;
    for (name, _, dir) in stored.iter().filter(|(n, ..)| surplus.contains(n)) {
        match app.ask(&Request::MovePackageDelete { dir: dir.clone() }) {
            Err(e) if e.code() != "move-package-missing" => {
                run.end_step(1, StepState::Failed, &format!("{}: {}", e.code(), e.log()));
                return Err(helper_error(&e));
            }
            _ => {
                app.store.write(|s| s.move_packages.retain(|p| !(p.instance == instance && p.name == *name)));
                removed += 1;
            }
        }
    }
    run.end_step(1, StepState::Done, &format!("{removed} removed, {} kept", stored.len() - removed));
    Ok(made)
}

/// Makes what is there the wanted state of an installation; with a
/// template, its values become the wanted state for the installation's
/// structure.
pub fn adopt(app: &App, id: &str, template: Option<ncm_api::TemplateId>) -> Result<Profile, ApiError> {
    let facts = app.store.read(|s| s.system.clone());
    let (profile, record) = app.store.write(|s| {
        let r = s.instances.get_mut(id).ok_or_else(|| ApiError::new("not-found", "error-not-found"))?;
        if r.kind == InstanceKind::Aio {
            return Err(ApiError::new("aio-read-only", "error-aio-read-only"));
        }
        let observed = r.observed.clone().ok_or_else(|| ApiError::new("not-checked", "error-not-checked"))?;
        let mut profile = match template {
            Some(t) => ncm_core::adopt::with_template(&observed, r.kind, &facts, t),
            None => ncm_core::adopt::profile_from(&observed, r.kind, &facts),
        };
        if r.surroundings.redis_foreign {
            ncm_core::adopt::own_redis(&mut profile, &observed);
        }
        // The folders of the manager's own project are read from its compose
        // file, so a later rewrite keeps the data where it is.
        let compose = ncm_core::plan::file_key(&ncm_core::protocol::ManagedFile::Compose { project: profile.paths.project.clone() });
        if let Some(c) = r.surroundings.files.get(&compose) {
            for (dest, field) in [(":/var/lib/mysql", &mut profile.paths.database), (":/backups", &mut profile.paths.backups)] {
                if let Some(src) =
                    c.lines().find_map(|l| l.trim().trim_start_matches('-').trim().trim_matches('"').strip_suffix(dest).map(str::to_string))
                {
                    *field = src;
                }
            }
        }
        // The manager's own command line file is no part to leave alone.
        let cli = ncm_core::plan::file_key(&ncm_core::protocol::ManagedFile::PhpCliIni { php: profile.runtime.php_version.clone() });
        if r.surroundings.files.get(&cli).is_some_and(|c| c.contains("Manager for Nextcloud")) {
            profile.kept.leave_php_cli = false;
        }
        r.profile = Some(profile.clone());
        r.adopted = true;
        r.kept_known = true;
        remember_recommendations(r, &facts);
        // Whoever adopts it sees what there is: no news later.
        r.reported = Some(crate::drift::problems(r));
        Ok((profile, r.clone()))
    })?;
    if let Some(observed) = &record.observed {
        take_redis_password(app, &record, observed, &profile);
    }
    Ok(profile)
}

/// Update information for an installation.
pub fn update_info(app: &App, record: &InstanceRecord) -> ncm_api::UpdateInfo {
    let current = record.observed.as_ref().and_then(|o| o.nextcloud_version.clone());
    let major = current.as_deref().and_then(ncm_core::versions::major);
    let next = major.map(|m| m + 1);
    let php = record.observed.as_ref().and_then(|o| o.php_version.clone()).unwrap_or_default();
    let php_ok = next.and_then(|n| ncm_core::versions::php_supported(n, &php)).unwrap_or(true);
    let db = record.observed.as_ref().and_then(|o| o.database.clone());
    let database_ok = match (&db, current.as_deref()) {
        (Some(d), Some(v)) => d.version.as_deref().and_then(|dv| ncm_core::versions::database_support(&d.kind, dv, Some(v))).is_none(),
        _ => true,
    };
    let mut blockers = Vec::new();
    if !php_ok {
        blockers.push("update-blocker-php".into());
    }
    if !database_ok {
        blockers.push("update-blocker-database".into());
    }
    if record.kind != InstanceKind::Native {
        blockers.push("update-blocker-docker".into());
    }
    let services = record.observed.as_ref().map(|o| service_updates(app, o, major)).unwrap_or_default();
    ncm_api::UpdateInfo { current, next_major: next, php_ok, database_ok, blockers, services }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_requests_pass_the_helper_checks() {
        let facts = SystemFacts {
            memory_mb: 8192,
            php_versions: vec!["8.4".into()],
            php_backends: [("8.4".to_string(), 13)].into_iter().collect(),
            ..SystemFacts::default()
        };
        for kind in [RuntimeKind::Native, RuntimeKind::Docker] {
            let mut p = ncm_core::templates::build(ncm_api::TemplateId::Recommended, &facts);
            p.hostname = "cloud.example.com".into();
            p.runtime.kind = kind;
            p.nextcloud.mail = Some(ncm_api::MailSettings {
                host: "smtp.example.com".into(),
                port: 587,
                secure: "tls".into(),
                auth: true,
                user: "cloud".into(),
                ..ncm_api::MailSettings::default()
            });
            let r = InstallRequest {
                profile: p.clone(),
                admin_user: "admin".into(),
                admin_password: "correct horse battery".into(),
                admin_email: None,
            };
            let (keys, mut reqs, instance) = install_steps(&r, &facts).unwrap();
            assert_eq!(keys.len(), reqs.len());
            // The settings after the installation, with secrets.
            reqs.extend(config::nextcloud::commands(&p).into_iter().map(|c| Request::Occ { instance: instance.clone(), args: c.args }));
            for req in &reqs {
                ncm_core::protocol::precheck(req).unwrap_or_else(|e| panic!("{e}: {req:?}"));
            }
            // The admin password of the request is never part of a request.
            let text = serde_json::to_string(&reqs).unwrap();
            assert!(!text.contains("correct horse battery"));
        }
    }
}
