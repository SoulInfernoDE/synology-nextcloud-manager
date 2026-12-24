//! DSM tasks: the cron task of Nextcloud and the helper's own task.
//!
//! Facts (DSM 7.4): the Task Scheduler accepts only `root` and normal users
//! as owner, not `http`. The cron task is therefore a root task whose script
//! switches to `http` with `sudo -u http`. As root, `synowebapi` creates,
//! changes and deletes tasks without a password confirmation. Scheduled
//! tasks are stored as `/usr/syno/etc/synoschedule.d/root/<id>.task`.

use base64::Engine;
use ncm_core::protocol::{CronSpec, InstanceRef};
use serde_json::{Value, json};

use super::sys::webapi;

/// Name of the helper's own DSM task (boot-triggered, runs as root).
pub const HELPER_TASK: &str = "Manager for Nextcloud (root helper)";

/// Name of the task in this build: SynoCommunity's wizard calls it after
/// the package.
pub fn helper_task_name() -> String {
    if crate::state::COMMUNITY { format!("{}-bootup", crate::state::PACKAGE) } else { HELPER_TASK.to_string() }
}

const TASK_DIR: &str = "/usr/syno/etc/synoschedule.d/root";

#[derive(Debug, Clone, Default)]
pub struct Task {
    pub id: u64,
    pub name: String,
    pub enabled: bool,
    /// The command the task runs (as `http` when the script uses sudo).
    pub command: String,
    pub interval_minutes: u32,
    pub mail_on_error: bool,
}

fn parse_task(id: u64, text: &str) -> Task {
    let mut t = Task { id, ..Task::default() };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "name" => t.name = v.to_string(),
            "state" => t.enabled = v == "enabled",
            "cmd" => {
                let script =
                    base64::engine::general_purpose::STANDARD.decode(v).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
                t.command = script.trim().strip_prefix("sudo -u http ").unwrap_or(script.trim()).to_string();
            }
            "repeat min" => t.interval_minutes = v.parse().unwrap_or(0),
            "app args" => {
                let args: Value = serde_json::from_str(v).unwrap_or(Value::Null);
                t.mail_on_error = args.get("notify_enable").and_then(Value::as_bool).unwrap_or(false)
                    && args.get("notify_if_error").and_then(Value::as_bool).unwrap_or(false);
            }
            _ => {}
        }
    }
    t
}

pub fn all() -> Vec<Task> {
    let Ok(entries) = std::fs::read_dir(TASK_DIR) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let id: u64 = name.strip_suffix(".task")?.parse().ok()?;
            Some(parse_task(id, &std::fs::read_to_string(e.path()).ok()?))
        })
        .collect()
}

/// The task that runs `cron.php` of this installation.
pub fn find_cron(i: &InstanceRef) -> Option<ncm_api::CronTaskInfo> {
    let needle_native = format!("{}/cron.php", i.path);
    let needle_docker = format!("exec -u www-data {} php", i.container);
    let mut found: Vec<Task> = all()
        .into_iter()
        .filter(|t| t.command.contains(&needle_native) || (!i.container.is_empty() && t.command.contains(&needle_docker)))
        .collect();
    // An enabled task wins over old disabled ones.
    found.sort_by_key(|t| !t.enabled);
    found.first().map(super::observe::cron_info)
}

fn schedule(interval: u32) -> Value {
    json!({
        "date_type": 0, "repeat_date": 1001, "monthly_week": [], "week_day": "0,1,2,3,4,5,6",
        "hour": 0, "minute": 0, "repeat_hour": 0, "repeat_min": interval, "last_work_hour": 23,
    })
}

/// Creates or updates the cron task; disables older tasks for the same
/// installation (e.g. with an old PHP version). Answers the task id.
pub fn ensure_cron(spec: &CronSpec) -> Result<u64, String> {
    let script = if spec.user == "http" { format!("sudo -u http {}", spec.command) } else { spec.command.clone() };
    let extra = json!({ "notify_enable": spec.mail_on_error, "notify_mail": "", "notify_if_error": spec.mail_on_error, "script": script });
    let target = cron_target(&spec.command);
    let existing = all();
    let mine = existing.iter().find(|t| t.name == spec.name);
    let id = if let Some(task) = mine {
        webapi(
            "SYNO.Core.TaskScheduler",
            "set",
            4,
            &[
                ("id", json!(task.id)),
                ("name", json!(spec.name)),
                ("owner", json!("root")),
                ("real_owner", json!("root")),
                ("enable", json!(true)),
                ("type", json!("script")),
                ("schedule", schedule(spec.interval_minutes)),
                ("extra", extra),
            ],
        )?;
        task.id
    } else {
        let data = webapi(
            "SYNO.Core.TaskScheduler",
            "create",
            4,
            &[
                ("name", json!(spec.name)),
                ("owner", json!("root")),
                ("enable", json!(true)),
                ("type", json!("script")),
                ("schedule", schedule(spec.interval_minutes)),
                ("extra", extra),
            ],
        )?;
        data.get("id").and_then(Value::as_u64).ok_or("task-id")?
    };
    // Old tasks for the same installation: switch off, never delete.
    for t in existing.iter().filter(|t| t.id != id && t.enabled && target.is_some() && cron_target(&t.command) == target) {
        let _ = webapi(
            "SYNO.Core.TaskScheduler",
            "set_enable",
            2,
            &[("status", json!([{ "id": t.id, "real_owner": "root", "enable": false }]))],
        );
    }
    Ok(id)
}

/// Which installation a cron command belongs to: the `cron.php` path of a
/// native webroot, or the container of a Docker installation (all of them
/// run `/var/www/html/cron.php`, so the path alone says nothing).
fn cron_target(command: &str) -> Option<String> {
    let words: Vec<&str> = command.split_whitespace().collect();
    if let Some(rest) = command.trim().strip_prefix("docker exec ") {
        // `docker exec [-u USER] CONTAINER php -f /var/www/html/cron.php`
        let mut it = rest.split_whitespace();
        let mut container = None;
        while let Some(w) = it.next() {
            if ["-u", "--user", "-w", "--workdir"].contains(&w) {
                it.next();
            } else if !w.starts_with('-') {
                container = Some(w);
                break;
            }
        }
        let container = container.filter(|c| ncm_core::protocol::valid_container(c))?;
        return (words.last() == Some(&"/var/www/html/cron.php")).then(|| format!("docker:{container}"));
    }
    words.last().filter(|w| w.starts_with('/') && w.ends_with("/cron.php")).map(|w| format!("native:{w}"))
}

/// Whether a task's command runs the background jobs of an installation:
/// `cron.php` of its webroot, or inside its app container.
pub fn runs_cron_of(command: &str, i: &ncm_core::protocol::InstanceRef) -> bool {
    if i.kind == ncm_api::InstanceKind::Native {
        return command.contains(&format!("{}/cron.php", i.path));
    }
    let words: Vec<&str> = command.split_whitespace().collect();
    !i.container.is_empty() && words.contains(&"docker") && words.contains(&i.container.as_str()) && command.contains("/cron.php")
}

/// Switches the DSM tasks that run an installation's background jobs on or
/// off; answers their names. Used around a move's final state.
pub fn set_cron(i: &ncm_core::protocol::InstanceRef, enable: bool) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for t in all().iter().filter(|t| runs_cron_of(&t.command, i) && t.enabled != enable) {
        webapi("SYNO.Core.TaskScheduler", "set_enable", 2, &[("status", json!([{ "id": t.id, "real_owner": "root", "enable": enable }]))])?;
        names.push(t.name.clone());
    }
    Ok(names)
}

/// Switches off the manager's background job task (other modes than cron).
/// It stays in the Task Scheduler, so switching back re-enables it.
pub fn disable_cron(name: &str) -> Result<(), String> {
    for t in all().iter().filter(|t| t.name == name && t.enabled) {
        webapi("SYNO.Core.TaskScheduler", "set_enable", 2, &[("status", json!([{ "id": t.id, "real_owner": "root", "enable": false }]))])?;
    }
    Ok(())
}

/// Whether DSM still has the helper's boot task (looked up at most once a
/// minute). An update from 0.1.0 removed it while the helper kept running.
pub fn helper_task_exists() -> bool {
    use std::sync::Mutex;
    static LAST: Mutex<Option<(u64, bool)>> = Mutex::new(None);
    let now = ncm_core::now();
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, exists)) = *last
        && now < at + 60
    {
        return exists;
    }
    let exists = match webapi("SYNO.Core.EventScheduler", "get", 1, &[("task_name", json!(helper_task_name()))]) {
        Ok(data) => data.get("task_name").and_then(Value::as_str) == Some(helper_task_name().as_str()),
        // Unknown: do not raise an alarm.
        Err(_) => true,
    };
    *last = Some((now, exists));
    exists
}

/// Deletes the helper's own task (when the package is removed).
pub fn remove_helper_task() -> Result<(), String> {
    webapi("SYNO.Core.EventScheduler", "delete", 1, &[("task_name", json!(helper_task_name()))]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_task_files() {
        let cmd = base64::engine::general_purpose::STANDARD.encode("sudo -u http /usr/local/bin/php84 -f /volume1/web/nc/cron.php");
        let text = format!(
            "name=Nextcloud cron (nc)\nstate=enabled\ncmd={cmd}\nrepeat min=5\napp args={{\"notify_enable\":true,\"notify_if_error\":true}}\n"
        );
        let t = parse_task(7, &text);
        assert!(t.enabled);
        assert_eq!(t.interval_minutes, 5);
        assert!(t.mail_on_error);
        assert_eq!(t.command, "/usr/local/bin/php84 -f /volume1/web/nc/cron.php");
    }

    #[test]
    fn cron_tasks_match_only_their_installation() {
        let docker = |c: &str| format!("docker exec -u www-data {c} php -f /var/www/html/cron.php");
        assert_eq!(cron_target(&docker("nc-app")), Some("docker:nc-app".into()));
        assert_ne!(cron_target(&docker("nc-app")), cron_target(&docker("other-app")));
        assert_eq!(cron_target(&docker("nc-app")), cron_target("docker exec nc-app php -f /var/www/html/cron.php"));
        let native = |php: &str, root: &str| format!("/usr/local/bin/{php} -d apc.enable_cli=1 -f {root}/cron.php");
        // A new PHP version is the same installation; another webroot is not.
        assert_eq!(cron_target(&native("php82", "/volume1/web/nc")), cron_target(&native("php84", "/volume1/web/nc")));
        assert_ne!(cron_target(&native("php84", "/volume1/web/nc")), cron_target(&native("php84", "/volume1/web/nc2")));
        assert_ne!(cron_target(&native("php84", "/var/www/html")), cron_target(&docker("nc-app")));
        assert_eq!(cron_target("/usr/bin/backup.sh"), None);
        assert_eq!(cron_target(""), None);
    }
}
