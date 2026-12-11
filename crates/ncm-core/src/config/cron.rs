//! The DSM task that runs Nextcloud's background jobs.

use ncm_api::{Profile, RuntimeKind};

use super::php::php_binary;

/// Name of the task in DSM's Task Scheduler.
pub fn task_name(instance_name: &str) -> String {
    let clean: String = instance_name.chars().filter(|c| c.is_ascii_alphanumeric() || " -_".contains(*c)).take(40).collect();
    format!("Nextcloud cron ({})", clean.trim())
}

/// Whether a task name is one the manager gives its background job tasks.
pub fn is_manager_task(name: &str) -> bool {
    name.strip_prefix("Nextcloud cron (")
        .and_then(|rest| rest.strip_suffix(')'))
        .is_some_and(|inner| inner.len() <= 40 && inner.chars().all(|c| c.is_ascii_alphanumeric() || " -_".contains(c)))
}

/// The command of the task. Native: `cron.php` as `http` with the PHP
/// version of the profile (the task follows PHP changes). The `-d` options
/// are a fallback if the CLI ini file is missing after an update.
pub fn command(p: &Profile, container: &str) -> String {
    match p.runtime.kind {
        RuntimeKind::Native => format!(
            "{php} -d apc.enable_cli=1 -d memory_limit={mem} -f {root}/cron.php",
            php = php_binary(&p.runtime.php_version),
            mem = p.php.cli_memory_limit,
            root = p.paths.webroot,
        ),
        RuntimeKind::Docker => format!("docker exec -u www-data {container} php -f /var/www/html/cron.php"),
    }
}

/// The user the task runs as.
pub fn user(p: &Profile) -> &'static str {
    match p.runtime.kind {
        RuntimeKind::Native => "http",
        RuntimeKind::Docker => "root",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_command() {
        let c = command(&Profile::default(), "");
        assert_eq!(c, "/usr/local/bin/php84 -d apc.enable_cli=1 -d memory_limit=1G -f /volume1/web/nextcloud/cron.php");
        assert_eq!(task_name("cloud; rm -rf /"), "Nextcloud cron (cloud rm -rf)");
    }
}
