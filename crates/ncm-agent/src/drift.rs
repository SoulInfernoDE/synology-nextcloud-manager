//! The regular check: what DSM, a PHP package or an update of Nextcloud
//! changed, and a message to the administrators when that is a problem.
//!
//! It only reads and reports; nothing is ever changed or fixed here. A
//! change of versions is seen from files DSM has anyway, so no hook, no
//! boot task and no right beyond those of every other check is needed.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use ncm_api::{Finding, Group, InstanceKind, Observed, Severity, StepState, SystemFacts};
use ncm_core::protocol::Request;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::app::App;
use crate::engine::{Outcome, check, facts};
use crate::jobs::{self, Run, Spec, step};
use crate::push;
use crate::state::InstanceRecord;

/// How long after the start the first look is taken: containers are up and
/// the DSM task for background jobs has run by then.
const FIRST_LOOK: Duration = Duration::from_secs(600);
/// Seconds before each try to renew the findings after an update of the
/// manager. The first one soon, as somebody is probably watching.
const RENEW_LOOKS: [u64; 6] = [3, 10, 30, 60, 120, 300];
/// Between two looks while something is not ready yet.
const NEXT_LOOK: Duration = Duration::from_secs(300);
/// Looks before the regular schedule takes over (about two hours).
const LOOKS: u32 = 24;

/// The versions at the last thorough check that worked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Versions {
    pub dsm: String,
    /// Version of the PHP package the installation uses; empty for one in
    /// containers, which brings its own PHP.
    #[serde(default)]
    pub php: String,
    #[serde(default)]
    pub nextcloud: String,
}

impl Versions {
    pub fn now(r: &InstanceRecord, facts: &SystemFacts, o: &Observed) -> Self {
        Self { dsm: facts.dsm_version.clone(), php: php_package(r, facts), nextcloud: o.nextcloud_version.clone().unwrap_or_default() }
    }
}

fn php_package(r: &InstanceRecord, facts: &SystemFacts) -> String {
    if r.kind == InstanceKind::Native { facts.php_packages.get(&r.php).cloned().unwrap_or_default() } else { String::new() }
}

/// Whether an installation is in normal operation: no maintenance, no
/// update halfway, and its database and Redis answer. Anything else says
/// little about lasting problems, so it is looked at again later.
pub fn calm(o: &Observed) -> bool {
    let database = o.database.is_some() || !matches!(o.system_config.get("dbtype").and_then(Value::as_str), Some("mysql" | "pgsql"));
    // Without the extension the command line cannot ask Redis at all.
    let redis = o.redis.is_some() || !o.system_config.contains_key("redis") || !o.php_extensions_cli.iter().any(|e| e == "redis");
    o.installed && !o.maintenance && !o.needs_db_upgrade && database && redis
}

/// Whether DSM or the PHP package changed since the last thorough check.
fn system_changed(r: &InstanceRecord, facts: &SystemFacts) -> bool {
    r.deep_seen.as_ref().is_some_and(|v| v.dsm != facts.dsm_version || v.php != php_package(r, facts))
}

/// Whether the regular check of this installation has to be a thorough one.
fn deep_due(r: &InstanceRecord, facts: &SystemFacts) -> bool {
    let nextcloud = r.observed.as_ref().and_then(|o| o.nextcloud_version.as_deref()).unwrap_or_default();
    r.deep_seen.as_ref().is_none_or(|v| v.nextcloud != nextcloud) || system_changed(r, facts)
}

/// Installations the regular check looks at: not those that moved away.
fn watched(app: &App) -> Vec<String> {
    app.store.read(|s| s.instances.values().filter(|r| r.adopted && r.moved_at.is_none()).map(|r| r.id.clone()).collect())
}

/// Installations to check soon after the start, because DSM or their PHP
/// package changed while the manager was not running.
pub fn changed_since(app: &App, facts: &SystemFacts) -> Vec<String> {
    let ids = watched(app);
    app.store.read(|s| ids.into_iter().filter(|id| s.instances.get(id).is_some_and(|r| system_changed(r, facts))).collect())
}

/// The findings the regular check is about.
fn matters(f: &Finding) -> bool {
    f.severity == Severity::Critical || (f.group == Group::AfterUpdate && f.severity > Severity::Info)
}

/// Problems worth a message, by a key that stays the same: not what the
/// user chose or decided to keep.
pub fn problems(r: &InstanceRecord) -> BTreeSet<String> {
    r.findings
        .iter()
        .filter(|f| matters(f) && !f.own_choice && !f.settings.iter().any(|k| r.kept_choices.contains_key(k)))
        .map(|f| f.args.get("name").map_or_else(|| f.id.clone(), |name| format!("{}:{name}", f.id)))
        .collect()
}

/// After every check: a problem that is gone counts as new when it returns.
pub fn forget_solved(r: &mut InstanceRecord) {
    if r.observed.as_ref().is_some_and(calm) && r.reported.is_some() {
        let now = problems(r);
        if let Some(known) = &mut r.reported {
            known.retain(|k| now.contains(k));
        }
    }
}

/// Someone started the check and sees its result: nothing of it is news.
pub fn seen(app: &App, id: &str) {
    app.store.write(|s| {
        if let Some(r) = s.instances.get_mut(id).filter(|r| r.observed.as_ref().is_some_and(calm)) {
            r.reported = Some(problems(r));
        }
    });
}

/// The regular check: a quick check of every installation, plus a thorough
/// one where DSM, its PHP package or Nextcloud changed since the last
/// thorough check that worked.
pub fn run(run: &Run) -> Outcome {
    let app = &run.app;
    let automatic = run.job().is_some_and(|j| j.user == "system");
    let facts = facts(app);
    let ids = watched(app);
    run.set_steps(
        ids.iter()
            .map(|id| {
                let mut s = step("step-check");
                s.args.insert("instance".into(), id.clone());
                s
            })
            .collect(),
    );
    let before = app.store.read(|s| s.drift.clone()).unwrap_or_default();
    let mut report = ncm_api::DriftReport {
        checked_at: ncm_core::now(),
        dsm_version: facts.dsm_version.clone(),
        php_packages: facts.php_versions.iter().map(|v| (v.clone(), facts.php_packages.get(v).cloned().unwrap_or_default())).collect(),
        instances: BTreeMap::new(),
    };
    let mut deep = false;
    let mut news: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (n, id) in ids.iter().enumerate() {
        run.start_step(n);
        let record = || app.store.read(|s| s.instances.get(id).cloned());
        let normal = || record().is_some_and(|r| r.observed.as_ref().is_some_and(calm));
        // Quick first: it tells the version of Nextcloud and whether this is
        // a good moment at all. What fails or waits is made up for later,
        // as the versions are only remembered after a thorough check.
        let mut result = check(app, id, false);
        if result.is_ok() && normal() && record().is_some_and(|r| deep_due(&r, &facts)) {
            deep = true;
            result = check(app, id, true);
        }
        match result {
            Ok(f) => {
                let drift: Vec<Finding> = f.into_iter().filter(matters).collect();
                run.end_step(n, StepState::Done, &format!("{} drift findings", drift.len()));
                report.instances.insert(id.clone(), drift);
            }
            Err(e) => {
                run.end_step(n, StepState::Failed, &e.code);
                if let Some(old) = before.instances.get(id) {
                    report.instances.insert(id.clone(), old.clone());
                }
                continue;
            }
        }
        if !normal() {
            continue;
        }
        match record().map(|r| (problems(&r), r.reported)) {
            // The first look of this version, or somebody is watching.
            Some((_, None)) => seen(app, id),
            Some(_) if !automatic => seen(app, id),
            Some((now, Some(known))) => {
                let new: BTreeSet<String> = now.difference(&known).cloned().collect();
                if !new.is_empty() {
                    news.insert(id.clone(), new);
                }
            }
            None => {}
        }
    }
    app.store.write(|s| s.drift = Some(report));
    let told = tell(app, &news);
    Ok(Some(json!({ "deep": deep, "told": told })))
}

/// One message for everything new. What could not be told stays new.
fn tell(app: &Arc<App>, news: &BTreeMap<String, BTreeSet<String>>) -> usize {
    let count: usize = news.values().map(BTreeSet::len).sum();
    if count == 0 {
        return 0;
    }
    let names: Vec<String> = app.store.read(|s| news.keys().filter_map(|id| s.instances.get(id)).map(|r| r.name.clone()).collect());
    let request = Request::NotifyProblems { names: names.clone(), count: u32::try_from(count).unwrap_or(u32::MAX) };
    let sent = app.ask(&request).ok().and_then(|v| v.get("sent").and_then(Value::as_bool)).unwrap_or(false);
    if !sent {
        return 0;
    }
    push::tell(app, ncm_api::MessageKind::ProblemsFound, names, u32::try_from(count).unwrap_or(u32::MAX));
    app.store.write(|s| {
        for (id, new) in news {
            if let Some(r) = s.instances.get_mut(id) {
                r.reported.get_or_insert_default().extend(new.iter().cloned());
            }
        }
    });
    count
}

/// Whether a job runs that the regular check must not get in the way of. A
/// paused one waits for a person and may do so for weeks.
fn busy(app: &App) -> bool {
    let jobs = app.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    jobs.values().any(|j| !j.state.finished() && j.state != ncm_api::JobState::Paused)
}

/// What the first hours after the start have to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Nothing changed, or everything is checked.
    Done,
    /// The helper, a container or an update is not ready.
    Later,
    /// A check can run now.
    Check,
}

/// One look after the start. Without a change nothing is checked.
pub fn look(app: &App) -> Look {
    if app.store.read(|s| s.settings.drift_check_hours) == 0 {
        return Look::Done;
    }
    // Asked directly: remembered facts would hide the change.
    let Some(facts) = app.ask(&Request::Facts).ok().and_then(|v| serde_json::from_value::<SystemFacts>(v).ok()) else {
        return Look::Later;
    };
    let changed = changed_since(app, &facts);
    if changed.is_empty() {
        return Look::Done;
    }
    if busy(app) {
        return Look::Later;
    }
    let ready = changed.iter().any(|id| {
        check(app, id, false).is_ok() && app.store.read(|s| s.instances.get(id).and_then(|r| r.observed.as_ref()).is_some_and(calm))
    });
    if ready { Look::Check } else { Look::Later }
}

/// Installations whose findings were made by another version of the manager:
/// they lack what this one can tell or fix.
fn outdated(app: &App) -> Vec<String> {
    let ids = watched(app);
    app.store.read(|s| {
        ids.into_iter()
            .filter(|id| s.instances.get(id).is_some_and(|r| r.checked_at.is_some() && r.checked_with != env!("CARGO_PKG_VERSION")))
            .collect()
    })
}

/// After an update of the manager: the findings are made anew, quietly. A
/// new problem among them is told by the next regular check. `false` if
/// something is left to do.
pub fn renew(app: &App) -> bool {
    if outdated(app).is_empty() {
        return true;
    }
    if busy(app) {
        return false;
    }
    for id in outdated(app) {
        if check(app, &id, false).is_err() {
            return false;
        }
    }
    outdated(app).is_empty()
}

fn after_start(app: &Arc<App>) {
    for wait in RENEW_LOOKS {
        std::thread::sleep(Duration::from_secs(wait));
        if renew(app) {
            break;
        }
    }
    let mut wait = FIRST_LOOK;
    for _ in 0..LOOKS {
        std::thread::sleep(wait);
        wait = NEXT_LOOK;
        match look(app) {
            Look::Done => return,
            Look::Later => {}
            // The next look sees whether something is left.
            Look::Check => {
                jobs::start(app, Spec::Drift, "system");
            }
        }
    }
}

/// Runs the regular check every `drift_check_hours` in the background, and
/// soon after the start when DSM or PHP changed.
pub fn start(app: Arc<App>) {
    std::thread::spawn(move || {
        after_start(&app);
        loop {
            let hours = app.store.read(|s| s.settings.drift_check_hours);
            std::thread::sleep(Duration::from_secs(u64::from(hours.max(1)) * 3600));
            if hours != 0 && !busy(&app) {
                jobs::start(&app, Spec::Drift, "system");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_normal_operation_counts() {
        let mut o = Observed { installed: true, ..Observed::default() };
        assert!(calm(&o));
        o.system_config.insert("dbtype".into(), json!("mysql"));
        assert!(!calm(&o), "the database does not answer yet");
        o.database = Some(ncm_api::DatabaseInfo::default());
        o.system_config.insert("redis".into(), json!({ "host": "/x/redis.sock" }));
        assert!(calm(&o), "the command line cannot ask Redis");
        o.php_extensions_cli.push("redis".into());
        assert!(!calm(&o), "Redis does not answer yet");
        o.redis = Some(ncm_api::RedisInfo::default());
        assert!(calm(&o));
        for f in [|o: &mut Observed| o.maintenance = true, |o: &mut Observed| o.needs_db_upgrade = true] {
            let mut other = o.clone();
            f(&mut other);
            assert!(!calm(&other));
        }
    }
}
