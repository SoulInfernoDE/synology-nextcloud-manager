//! MariaDB settings for Nextcloud.

use ncm_api::Profile;

/// `my.cnf` snippet for the container (`/etc/mysql/conf.d/`) or the
/// MariaDB 10 package (`/var/packages/MariaDB10/etc/my.cnf`).
pub fn server_cnf(p: &Profile, socket_path: Option<&str>) -> String {
    let d = &p.database;
    let mut out = String::from("# Written by Manager for Nextcloud. Changes here are overwritten.\n[mysqld]\n");
    let mut line = |k: &str, v: String| out.push_str(&format!("{k} = {v}\n"));
    line("character_set_server", d.character_set.clone());
    line("collation_server", d.collation.clone());
    line("transaction_isolation", d.transaction_isolation.clone());
    line("innodb_buffer_pool_size", d.buffer_pool_size.clone());
    line("innodb_log_file_size", d.log_file_size.clone());
    line("innodb_log_buffer_size", d.log_buffer_size.clone());
    line("innodb_file_per_table", "1".into());
    line("max_connections", d.max_connections.to_string());
    line("max_allowed_packet", d.max_allowed_packet.clone());
    line("tmp_table_size", d.tmp_table_size.clone());
    line("max_heap_table_size", d.tmp_table_size.clone());
    if d.binlog {
        line("log_bin", "mysql-bin".into());
        line("binlog_format", "ROW".into());
        line("binlog_expire_logs_seconds", (u64::from(d.binlog_expire_days) * 86400).to_string());
    } else {
        line("skip_log_bin", "1".into());
    }
    if d.slow_log {
        line("slow_query_log", "1".into());
        line("long_query_time", "2".into());
        line("log_queries_not_using_indexes", "0".into());
    } else {
        line("slow_query_log", "0".into());
    }
    // Named zones need MariaDB's time zone tables; the container gets `TZ`
    // instead and MariaDB follows the system zone (with its summer time).
    if !super::compose::zone(p).is_empty() {
        line("default_time_zone", "SYSTEM".into());
    }
    if let Some(socket) = socket_path {
        line("socket", socket.to_string());
        line("skip_networking", "1".into());
    }
    out.push_str("\n[client]\n");
    out.push_str(&format!("default_character_set = {}\n", d.character_set));
    if let Some(socket) = socket_path {
        out.push_str(&format!("socket = {socket}\n"));
    }
    out
}

/// The `[mysqld]` lines of the target for a database the user runs: the
/// values only, without socket and time zone, which depend on the setup.
pub fn user_snippet(p: &Profile) -> String {
    let cnf = server_cnf(p, None);
    let mysqld = cnf.split("\n[client]").next().unwrap_or_default();
    mysqld.lines().filter(|l| !l.starts_with('#') && !l.starts_with("default_time_zone")).map(|l| format!("{l}\n")).collect()
}

/// Variables `SHOW GLOBAL VARIABLES` reports and the profile sets, with the
/// wanted value in the server's own spelling.
pub fn wanted_variables(p: &Profile) -> Vec<(&'static str, String)> {
    let d = &p.database;
    let size = |s: &str| crate::units::parse_size(s).map(|b| b.to_string()).unwrap_or_default();
    vec![
        ("transaction_isolation", d.transaction_isolation.clone()),
        ("innodb_buffer_pool_size", size(&d.buffer_pool_size)),
        ("max_connections", d.max_connections.to_string()),
        ("max_allowed_packet", size(&d.max_allowed_packet)),
        ("character_set_server", d.character_set.clone()),
        ("log_bin", if d.binlog { "ON".into() } else { "OFF".into() }),
        ("slow_query_log", if d.slow_log { "ON".into() } else { "OFF".into() }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nextcloud_essentials() {
        let c = server_cnf(&Profile::default(), Some("/run/mysqld/mysqld.sock"));
        assert!(c.contains("transaction_isolation = READ-COMMITTED"));
        assert!(c.contains("character_set_server = utf8mb4"));
        assert!(c.contains("skip_log_bin = 1"));
        assert!(c.contains("skip_networking = 1"));
        assert!(c.contains("socket = /run/mysqld/mysqld.sock"));
    }

    #[test]
    fn binlog_with_expiry() {
        let mut p = Profile::default();
        p.database.binlog = true;
        let c = server_cnf(&p, None);
        assert!(c.contains("binlog_format = ROW"));
        assert!(c.contains("binlog_expire_logs_seconds = 604800"));
        assert!(!c.contains("skip_networking"));
    }

    #[test]
    fn one_zone_through_the_container() {
        let mut p = Profile::default();
        p.php.timezone = "Europe/Berlin".into();
        let cnf = server_cnf(&p, Some("/run/mysqld/mysqld.sock"));
        assert!(cnf.contains("default_time_zone = SYSTEM"), "{cnf}");
        crate::config::guard::managed_file(&crate::protocol::ManagedFile::MariadbCnf { project: "/volume1/docker/x".into() }, &cnf)
            .unwrap();
        let compose = crate::config::compose::native_services(&p);
        assert_eq!(compose.matches("TZ: \"Europe/Berlin\"").count(), 2, "{compose}");
        crate::config::guard::managed_file(&crate::protocol::ManagedFile::Compose { project: "/volume1/docker/x".into() }, &compose)
            .unwrap();
    }
}
