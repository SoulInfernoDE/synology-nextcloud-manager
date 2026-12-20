//! Adopting an installation changes nothing: planning every area for the
//! adopted profile gives no step. The installation is shaped like a real
//! hand-made setup (values of an anonymized snapshot): Web Station with
//! Apache, PHP tuned by hand, MariaDB and Redis in a Compose project of the
//! user's own, a DSM task of the user's own for cron.

use ncm_api::*;
use ncm_core::rules::Fix;
use ncm_core::{adopt, config::php, plan};
use serde_json::json;

fn prod() -> Observed {
    let mut o = Observed {
        installed: true,
        nextcloud_version: Some("35.0.3".into()),
        php_version: Some("8.4.28".into()),
        webroot: "/volume1/web/nextcloud".into(),
        datadirectory: Some("/volume5/ncdata".into()),
        background_mode: Some("cron".into()),
        ..Observed::default()
    };
    let sc = |o: &mut Observed, k: &str, v: serde_json::Value| {
        o.system_config.insert(k.into(), v);
    };
    sc(&mut o, "dbtype", json!("mysql"));
    sc(&mut o, "dbhost", json!("localhost:/volume1/docker/stack/sockets/mariadb/mysqld.sock"));
    sc(&mut o, "dbname", json!("nextcloud"));
    sc(&mut o, "dbuser", json!("nextcloud"));
    for k in ["memcache.local", "memcache.distributed", "memcache.locking"] {
        sc(&mut o, k, json!("\\OC\\Memcache\\Redis"));
    }
    sc(
        &mut o,
        "redis",
        json!({"host": "/volume1/docker/stack/sockets/redis/redis.sock", "port": 0, "timeout": 0.0, "read_timeout": 0.0, "dbindex": 0}),
    );
    sc(&mut o, "overwrite.cli.url", json!("https://cloud.example.com"));
    sc(&mut o, "overwriteprotocol", json!("https"));
    sc(&mut o, "trusted_domains", json!(["cloud.example.com"]));
    sc(&mut o, "htaccess.RewriteBase", json!("/"));
    sc(&mut o, "default_phone_region", json!("DE"));
    sc(&mut o, "maintenance_window_start", json!(2));
    sc(&mut o, "loglevel", json!(2));
    sc(&mut o, "logfile", json!("/volume1/logs/nextcloud.log"));
    sc(&mut o, "log_type", json!("file"));
    o.secrets.insert("redis.password".into(), true);
    o.secrets.insert("dbpassword".into(), true);
    for (k, v) in [
        ("core.backgroundjobs_mode", "cron"),
        ("core.shareapi_default_expire_date", "yes"),
        ("core.shareapi_expire_after_n_days", "30"),
        ("core.shareapi_allow_share_dialog_user_enumeration", "no"),
        ("files.default_quota", "200,3 MB"),
        ("settings.profile_enabled_by_default", "0"),
    ] {
        o.app_config.insert(k.into(), v.into());
    }
    for (k, v) in [
        ("memory_limit", "200G"),
        ("upload_max_filesize", "200G"),
        ("post_max_size", "200G"),
        ("max_execution_time", "3600"),
        ("max_input_time", "-1"),
        ("default_socket_timeout", "3600"),
        ("output_buffering", "0"),
        ("opcache.enable", "1"),
        ("opcache.memory_consumption", "513"),
        ("opcache.interned_strings_buffer", "64"),
        ("opcache.max_accelerated_files", "100000"),
        ("opcache.revalidate_freq", "60"),
        ("apc.enabled", "1"),
        ("apc.shm_size", "513M"),
        ("session.save_handler", "redis"),
        (
            "session.save_path",
            "unix:///volume1/docker/stack/sockets/redis/redis.sock?persistent=1&database=10&auth=@@NCM_SECRET:redis_external_password@@",
        ),
        ("date.timezone", "Europe/Amsterdam"),
        ("mysqli.default_socket", "/volume1/docker/stack/sockets/mariadb/mysqld.sock"),
        ("pdo_mysql.default_socket", "/volume1/docker/stack/sockets/mariadb/mysqld.sock"),
    ] {
        o.php_fpm.insert(k.into(), v.into());
    }
    for (k, v) in [("memory_limit", "20G"), ("apc.enable_cli", "1"), ("date.timezone", "Europe/Amsterdam"), ("opcache.enable_cli", "1")] {
        o.php_cli.insert(k.into(), v.into());
    }
    let ext = [
        "bcmath",
        "bz2",
        "calendar",
        "curl",
        "exif",
        "ftp",
        "gd",
        "gmp",
        "iconv",
        "imagick",
        "intl",
        "mbstring",
        "mysqli",
        "openssl",
        "pdo_mysql",
        "posix",
        "redis",
        "sockets",
        "sodium",
        "sysvsem",
        "zip",
        "zlib",
        "apcu",
    ];
    o.php_extensions_fpm = ext.iter().map(|s| s.to_string()).collect();
    o.php_extensions_cli = o.php_extensions_fpm.clone();
    o.redis_in_extension_list = Some(false);
    o.open_basedir = Some("/proc/meminfo:/dev/urandom:/tmp/var/services/web:/volume1/web/nextcloud:/volume5/ncdata:/volume1/docker/stack/sockets:/volume1/logs".into());
    o.fpm =
        Some(FpmSettings { mode: "dynamic".into(), max_children: 102, start_servers: 20, min_spare_servers: 10, max_spare_servers: 50 });
    o.web_service = Some(WebServiceInfo {
        id: "svc".into(),
        backend: "apache".into(),
        php_profile: Some("NextCloud".into()),
        php_profile_uuid: Some("123e4567-e89b-42d3-a456-426614174000".into()),
        profile_shared_with: Vec::new(),
        connect_timeout: 3600,
        read_timeout: 3600,
        send_timeout: 3600,
    });
    o.portal = Some(PortalInfo { id: "p1".into(), fqdn: "cloud.example.com".into(), https: true, hsts: true });
    o.database = Some(DatabaseInfo {
        kind: "mariadb".into(),
        version: Some("11.8.9".into()),
        socket: None,
        largest_tables: vec![],
        variables: [
            ("transaction_isolation", "READ-COMMITTED"),
            ("innodb_buffer_pool_size", "1073741824"),
            ("max_connections", "500"),
            ("max_allowed_packet", "134217728"),
            ("character_set_server", "utf8mb4"),
            ("collation_server", "utf8mb4_general_ci"),
            ("log_bin", "ON"),
            ("binlog_expire_logs_seconds", "0"),
            ("slow_query_log", "ON"),
            ("tmp_table_size", "67108864"),
            ("innodb_log_file_size", "268435456"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect(),
        ..DatabaseInfo::default()
    });
    o.redis = Some(RedisInfo {
        version: Some("8.2".into()),
        socket: Some("/volume1/docker/stack/sockets/redis/redis.sock".into()),
        password_set: true,
        used_memory: Some(2_500_000),
        maxmemory: Some(0),
        policy: Some("noeviction".into()),
        hit_rate: Some(0.96),
    });
    o.cron_task = Some(CronTaskInfo {
        name: "Nextcloud Cron".into(),
        enabled: true,
        command: "sudo -u http php84 -f /volume1/web/nextcloud/cron.php".into(),
        interval_minutes: 5,
        mail_on_error: false,
    });
    o.last_cron = Some(u64::MAX / 2);
    o
}

fn facts() -> SystemFacts {
    SystemFacts {
        memory_mb: 20480,
        cpu_cores: 4,
        timezone: "Europe/Amsterdam".into(),
        php_versions: vec!["8.4".into()],
        web_station: true,
        container_manager: true,
        ..SystemFacts::default()
    }
}

/// The surroundings as the agent reads them: the current Web Station
/// profile and the files of the parts.
fn surroundings(o: &Observed, p: &Profile) -> plan::Surroundings {
    plan::Surroundings {
        php_profile_uuid: Some("123e4567-e89b-42d3-a456-426614174000".into()),
        php_backend: Some(13),
        service_id: Some("svc".into()),
        portal_id: Some("p1".into()),
        cron_name: "Nextcloud Cron".into(),
        redis_foreign: true,
        php_profile: Some(plan::current_php_profile(o, p)),
        ..Default::default()
    }
}

const AREAS: &[Fix] = &[
    Fix::PhpProfile,
    Fix::PhpCli,
    Fix::Sysctl,
    Fix::NextcloudConfig,
    Fix::CronTask,
    Fix::ApacheConf,
    Fix::WebService,
    Fix::SettingsPhp,
    Fix::SettingsNextcloud,
    Fix::RedisSwitch,
    Fix::DbConfig,
    Fix::RedisConfig,
];

fn plan_all(o: &Observed, p: &Profile) -> Vec<String> {
    let i = ncm_core::protocol::InstanceRef {
        kind: InstanceKind::Native,
        path: o.webroot.clone(),
        container: String::new(),
        php: "8.4".into(),
    };
    let (steps, _) = plan::build(AREAS, p, o, &facts(), &i, &surroundings(o, p), "plan1");
    steps
        .iter()
        // Connection checks only read.
        .filter(|s| !matches!(s.change.title.as_str(), "change-redis-check" | "change-redis-verify"))
        .map(|s| format!("{} {} {}", s.change.title, s.change.target, s.change.diff))
        .collect()
}

/// A fresh installation as Synology's defaults leave it: AJAX background
/// jobs, no Redis, no task, PHP untouched.
fn fresh() -> Observed {
    let mut o = Observed {
        installed: true,
        nextcloud_version: Some("35.0.3".into()),
        php_version: Some("8.4.28".into()),
        webroot: "/volume1/web/nextcloud".into(),
        datadirectory: Some("/volume1/web/nextcloud/data".into()),
        background_mode: Some("ajax".into()),
        open_basedir: Some("/proc/meminfo:/dev/urandom:/tmp/var/services/web:/volume1/web/nextcloud".into()),
        ..Observed::default()
    };
    o.system_config.insert("dbtype".into(), json!("mysql"));
    o.system_config.insert("dbhost".into(), json!("localhost:/run/mysqld/mysqld10.sock"));
    o.system_config.insert("trusted_domains".into(), json!(["localhost"]));
    o.system_config.insert("overwrite.cli.url".into(), json!("http://localhost"));
    for (k, v) in [
        ("memory_limit", "128M"),
        ("upload_max_filesize", "32M"),
        ("post_max_size", "32M"),
        ("max_execution_time", "240"),
        ("output_buffering", "4096"),
        ("date.timezone", "Europe/Amsterdam"),
    ] {
        o.php_fpm.insert(k.into(), v.into());
    }
    o.php_extensions_fpm = ["curl", "gd", "intl", "mysqli", "pdo_mysql", "zip"].iter().map(|s| s.to_string()).collect();
    o.php_extensions_cli = o.php_extensions_fpm.clone();
    o.fpm = Some(FpmSettings { mode: "dynamic".into(), max_children: 20, start_servers: 2, min_spare_servers: 1, max_spare_servers: 3 });
    o.web_service = Some(WebServiceInfo {
        id: "svc".into(),
        backend: "apache".into(),
        php_profile: Some("Default".into()),
        connect_timeout: 60,
        read_timeout: 60,
        send_timeout: 60,
        ..Default::default()
    });
    o
}

#[test]
fn adopting_a_fresh_installation_changes_nothing() {
    let o = fresh();
    let p = adopt::profile_from(&o, InstanceKind::Native, &facts());
    let steps = plan_all(&o, &p);
    assert!(steps.is_empty(), "an adopted installation would change:\n{}", steps.join("\n"));
}

#[test]
fn adopting_as_it_is_changes_nothing() {
    let o = prod();
    let mut p = adopt::profile_from(&o, InstanceKind::Native, &facts());
    adopt::own_redis(&mut p, &o);
    let steps = plan_all(&o, &p);
    assert!(steps.is_empty(), "an adopted installation would change:\n{}", steps.join("\n"));
}

/// An installation the manager set up itself: its own project, kernel block
/// and Apache block. Adopting it again leaves all of them as they are.
#[test]
fn adopting_the_managers_own_project_changes_nothing() {
    let mut o = prod();
    o.sysctl_managed = true;
    o.apache_user_conf_managed = true;
    o.sysctl.insert("vm.overcommit_memory".into(), "1".into());
    o.sysctl.insert("vm.swappiness".into(), "60".into());
    // The manager's own Redis has the manager's password.
    let path = o.php_fpm["session.save_path"].replace("redis_external_password", "redis_password");
    o.php_fpm.insert("session.save_path".into(), path);
    let p = adopt::profile_from(&o, InstanceKind::Native, &facts());
    let i = ncm_core::protocol::InstanceRef {
        kind: InstanceKind::Native,
        path: o.webroot.clone(),
        container: String::new(),
        php: "8.4".into(),
    };
    let mut s = surroundings(&o, &p);
    s.project_managed = true;
    s.redis_foreign = false;
    let (steps, _) = plan::build(AREAS, &p, &o, &facts(), &i, &s, "plan1");
    let changed: Vec<String> = steps
        .iter()
        .filter(|s| !matches!(s.change.title.as_str(), "change-redis-check" | "change-redis-verify"))
        .map(|s| format!("{} {}", s.change.title, s.change.target))
        .collect();
    assert!(changed.is_empty(), "{changed:?}");
    assert!(p.kept.leave_containers && p.kept.leave_sysctl && p.kept.leave_web_conf);
}

/// The session line written in another order, with `weight=1`, and a
/// database socket named after MariaDB: adopting keeps both as they are,
/// and the recommendation names the same socket.
#[test]
fn the_users_own_spelling_stays() {
    let mut o = prod();
    let sock = "/volume1/docker/stack/sockets/mariadb/mariadb.sock";
    o.system_config.insert("dbhost".into(), json!(format!("localhost:{sock}")));
    o.php_fpm.insert("mysqli.default_socket".into(), sock.into());
    o.php_fpm.insert("pdo_mysql.default_socket".into(), sock.into());
    o.php_fpm.insert(
        "session.save_path".into(),
        "unix:///volume1/docker/stack/sockets/redis/redis.sock?auth=@@NCM_SECRET:redis_external_password@@&persistent=1&weight=1&database=10".into(),
    );
    o.open_basedir =
        Some(o.open_basedir.clone().unwrap().replace("/volume1/docker/stack/sockets:", "/volume1/docker/stack/sockets/mariadb:"));
    let mut p = adopt::profile_from(&o, InstanceKind::Native, &facts());
    adopt::own_redis(&mut p, &o);
    let steps = plan_all(&o, &p);
    assert!(steps.is_empty(), "an adopted installation would change:\n{}", steps.join("\n"));
    // Nothing about the socket is kept: the target already names it.
    assert!(!p.kept.php_ini.contains_key("mysqli.default_socket"), "{:?}", p.kept.php_ini);
    let rec = adopt::with_template(&o, InstanceKind::Native, &facts(), ncm_core::templates::suggested(&facts()));
    assert_eq!(php::fpm_settings(&rec)["mysqli.default_socket"], sock);
    assert!(php::open_basedir(&rec, &facts()).contains("/volume1/docker/stack/sockets/mariadb"));
    assert!(!php::open_basedir(&rec, &facts()).contains("/mysqld"));
}

#[test]
fn a_recommendation_taken_changes_only_that() {
    let o = prod();
    let mut p = adopt::profile_from(&o, InstanceKind::Native, &facts());
    adopt::own_redis(&mut p, &o);
    // The typo in open_basedir: take the composed value, nothing else.
    p.kept.open_basedir.clear();
    let steps = plan_all(&o, &p);
    assert_eq!(steps.len(), 1, "{}", steps.join("\n"));
    let diff = &steps[0];
    assert!(diff.starts_with("change-php-profile"), "{diff}");
    let changed: Vec<&str> = diff
        .lines()
        .filter(|l| l.starts_with('+') || l.starts_with('-'))
        .filter(|l| !l.starts_with("+++") && !l.starts_with("---"))
        .collect();
    assert!(changed.iter().all(|l| l.contains("open_basedir")), "{changed:?}");
    // What an adoption keeps is listed, so it can be offered one by one.
    assert!(p.kept.leave_cron && p.kept.leave_php_cli && p.kept.leave_web_conf && p.kept.leave_sysctl);
    assert!(p.kept.nextcloud_unset.iter().any(|k| k == "activity_expire_days"), "{:?}", p.kept.nextcloud_unset);
}

/// The profile as Web Station stores it, as 0.4.3 observes it: the user's
/// own description, switches, an extra extension and PHP values the manager
/// does not know, and the session password masked.
#[test]
fn a_change_keeps_the_rest_of_the_users_profile() {
    let mut o = prod();
    let path = "unix:///volume1/docker/stack/sockets/redis/redis.sock?auth=***&persistent=1&weight=1&database=10";
    o.php_fpm.insert("session.save_path".into(), path.into());
    let mut settings: serde_json::Map<String, serde_json::Value> = o.php_fpm.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    settings.insert("max_file_uploads".into(), json!("50"));
    settings.insert("session.gc_maxlifetime".into(), json!("86400"));
    let mut extensions: Vec<String> = o.php_extensions_fpm.iter().filter(|e| php::profile_extension(e)).cloned().collect();
    extensions.push("ssh2".into());
    o.web_profile = Some(json!({
        "profile_name": "NextCloud",
        "profile_desc": "My Nextcloud",
        "enable_cache": true,
        "display_errors": false,
        "enable_xdebug": false,
        "custom_open_basedir": true,
        "open_basedir": o.open_basedir,
        "fpm_settings": o.fpm,
        "extensions": extensions,
        "php_settings": settings,
    }));
    let mut p = adopt::profile_from(&o, InstanceKind::Native, &facts());
    adopt::own_redis(&mut p, &o);
    // Adopting changes nothing, the masked password and spelling included.
    let steps = plan_all(&o, &p);
    assert!(steps.is_empty(), "an adopted installation would change:\n{}", steps.join("\n"));
    // A recommendation taken: only its line changes, the rest goes along.
    p.kept.open_basedir.clear();
    let i = ncm_core::protocol::InstanceRef {
        kind: InstanceKind::Native,
        path: o.webroot.clone(),
        container: String::new(),
        php: "8.4".into(),
    };
    let (steps, _) = plan::build(AREAS, &p, &o, &facts(), &i, &surroundings(&o, &p), "plan1");
    let step = steps.iter().find(|s| s.change.title == "change-php-profile").expect("a profile change");
    let changed: Vec<&str> = step
        .change
        .diff
        .lines()
        .filter(|l| (l.starts_with('+') || l.starts_with('-')) && !l.starts_with("+++") && !l.starts_with("---"))
        .collect();
    assert!(changed.iter().all(|l| l.contains("open_basedir")), "{changed:?}");
    let ncm_core::protocol::Request::WebStation { call: ncm_core::protocol::WebStation::PhpProfile { profile, managed, keep }, .. } =
        &step.request
    else {
        panic!("{:?}", step.request)
    };
    // A change, whatever it names: the helper never replaces the profile.
    assert!(*keep);
    // The user's own values do not go to the helper (its allowlist would
    // refuse what it does not know); it takes them from Web Station.
    assert!(profile["php_settings"].get("max_file_uploads").is_none(), "{profile}");
    assert!(profile.get("profile_desc").is_none(), "{profile}");
    assert!(!managed.contains(&"max_file_uploads".to_string()) && managed.contains(&"memory_limit".to_string()));
    // What the helper writes: the request laid onto the live profile.
    let written = php::onto(o.web_profile.as_ref(), profile.clone(), managed);
    assert_eq!(written["profile_desc"], "My Nextcloud");
    assert_eq!(written["php_settings"]["max_file_uploads"], "50");
    assert_eq!(written["php_settings"]["session.gc_maxlifetime"], "86400");
    assert!(written["extensions"].as_array().unwrap().contains(&json!("ssh2")));
    // The user's spelling of the session line, with the placeholder the
    // helper fills in, never the mask.
    let save_path = profile["php_settings"]["session.save_path"].as_str().unwrap();
    assert!(save_path.contains("auth=@@NCM_SECRET:redis_external_password@@&persistent=1&weight=1"), "{save_path}");
}

/// Another website uses the same PHP profile: the plan says so, and a
/// profile of its own copies it for this installation only.
#[test]
fn a_shared_profile_is_named_and_can_be_split() {
    let o = prod();
    let mut p = adopt::profile_from(&o, InstanceKind::Native, &facts());
    adopt::own_redis(&mut p, &o);
    p.kept.open_basedir.clear();
    let i = ncm_core::protocol::InstanceRef {
        kind: InstanceKind::Native,
        path: o.webroot.clone(),
        container: String::new(),
        php: "8.4".into(),
    };
    let mut s = surroundings(&o, &p);
    s.profile_shared_with = vec!["/volume1/web/blog".into()];
    let (_, warnings) = plan::build(AREAS, &p, &o, &facts(), &i, &s, "plan1");
    assert!(warnings.iter().any(|w| w == "plan-php-profile-shared"), "{warnings:?}");
    let step = plan::own_php_profile(&s, "NC-nextcloud", "plan2").expect("a step");
    assert_eq!(step.change.title, "change-php-profile-own");
    assert!(matches!(
        &step.request,
        ncm_core::protocol::Request::WebStation { call: ncm_core::protocol::WebStation::OwnPhpProfile { service, name, .. }, .. }
            if service == "svc" && name == "NC-nextcloud"
    ));
}

/// A target from before 0.4.0 still holds template values the installation
/// never had (APCu 128M, `max_input_time` 3600). A single improvement then
/// changes only its own value; the old differences stay for the settings
/// page. A time zone the profile does not set stays unset.
#[test]
fn a_single_improvement_changes_only_its_value() {
    let mut o = prod();
    o.php_fpm.insert("max_input_time".into(), "-1".into());
    o.php_fpm.insert("memory_limit".into(), "200G".into());
    let mut settings: serde_json::Map<String, serde_json::Value> = o.php_fpm.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    // The package's time zone is in effect, the profile does not set it.
    settings.remove("date.timezone");
    // A value of the user's own the helper's allowlist does not know.
    settings.insert("auto_prepend_file".into(), json!("/volume1/web/nextcloud/prepend.php"));
    o.web_profile = Some(json!({
        "profile_name": "NextCloud",
        "profile_desc": "",
        "enable_cache": true,
        "display_errors": false,
        "enable_xdebug": false,
        "custom_open_basedir": true,
        "open_basedir": o.open_basedir,
        "fpm_settings": o.fpm,
        "extensions": o.php_extensions_fpm.iter().filter(|e| php::profile_extension(e)).collect::<Vec<_>>(),
        "php_settings": settings,
    }));
    let mut fresh = adopt::profile_from(&o, InstanceKind::Native, &facts());
    adopt::own_redis(&mut fresh, &o);
    // Adopting now changes nothing, the time zone included.
    let steps = plan_all(&o, &fresh);
    assert!(steps.is_empty(), "an adopted installation would change:\n{}", steps.join("\n"));
    assert_eq!(fresh.kept.php_ini.get("date.timezone").map(String::as_str), Some(""), "{:?}", fresh.kept.php_ini);

    // An older target with template values.
    let mut stored = fresh.clone();
    stored.php.apcu_shm_size = "128M".into();
    stored.php.max_input_time = 3600;
    // The improvement: memory_limit 2G.
    let mut p = stored.clone();
    p.php.memory_limit = "2G".into();
    p.kept.php_ini.remove("memory_limit");
    let i = ncm_core::protocol::InstanceRef {
        kind: InstanceKind::Native,
        path: o.webroot.clone(),
        container: String::new(),
        php: "8.4".into(),
    };
    let lines = |s: &plan::Surroundings| {
        let (steps, _) = plan::build(&[Fix::SettingsPhp], &p, &o, &facts(), &i, s, "plan1");
        steps
            .iter()
            .flat_map(|st| st.change.diff.lines().map(str::to_string).collect::<Vec<_>>())
            .filter(|l| (l.starts_with('+') || l.starts_with('-')) && !l.starts_with("+++") && !l.starts_with("---"))
            .collect::<Vec<_>>()
    };
    // The whole PHP area brings the old template values along.
    let whole = lines(&surroundings(&o, &p));
    assert!(whole.iter().any(|l| l.contains("apc.shm_size")), "{whole:?}");
    // The single improvement does not.
    let mut s = surroundings(&o, &p);
    s.limit = Some(ncm_core::settings::limit(&["php.memory_limit".to_string()], &stored));
    let single = lines(&s);
    assert_eq!(single, vec!["-memory_limit = 200G".to_string(), "+memory_limit = 2G".to_string()], "{single:?}");
    // It does not block the change: only the manager's values go to the
    // helper, which accepts the request.
    let (steps, _) = plan::build(&[Fix::SettingsPhp], &p, &o, &facts(), &i, &s, "plan1");
    for st in &steps {
        assert!(ncm_core::protocol::precheck(&st.request).is_ok(), "{:?}", st.request);
    }
}

/// Kernel values, the DSM task and PHP's command line set up by the user as
/// the manager would: nothing to recommend and nothing to plan, even when
/// the user hands the parts over. What is missing is named, one by one.
#[test]
fn what_is_there_already_is_not_recommended() {
    use std::collections::BTreeMap;
    let mut o = prod();
    let own = "net.core.somaxconn = 65535\nnet.core.netdev_max_backlog=2000\nnet.ipv4.tcp_max_syn_backlog=2048\n\
               vm.overcommit_memory = 1\nnet.core.rmem_max = 25165824\n";
    o.sysctl = ncm_core::config::sysctl::parse(own);
    o.sysctl_file = o.sysctl.clone();
    for (k, v) in [("apc.enable_cli", "1"), ("opcache.enable_cli", "1"), ("date.timezone", "Europe/Amsterdam")] {
        o.php_cli.insert(k.into(), v.into());
    }
    o.cron_task.as_mut().unwrap().mail_on_error = true;
    let mut p = adopt::profile_from(&o, InstanceKind::Native, &facts());
    adopt::own_redis(&mut p, &o);
    let offered = |o: &Observed, p: &Profile| -> Vec<(String, Vec<String>)> {
        let rec = adopt::with_template(o, InstanceKind::Native, &facts(), ncm_core::templates::suggested(&facts()));
        ncm_core::settings::states(o, p, &rec, &facts(), &BTreeMap::new(), &BTreeMap::new())
            .into_iter()
            .filter(|s| s.own_choice && s.key.starts_with("kept.leave_"))
            .map(|s| (s.key, s.differences.into_iter().map(|d| d.name).collect()))
            .collect()
    };
    let left = offered(&o, &p);
    assert!(left.iter().all(|(k, _)| k == "kept.leave_web_conf"), "{left:?}");
    p.kept.leave_sysctl = false;
    let steps = plan_all(&o, &p);
    assert!(steps.is_empty(), "{}", steps.join("\n"));
    // Only one value is missing: only that one is named and written.
    o.sysctl.insert("net.core.netdev_max_backlog".into(), "1000".into());
    o.sysctl_file.remove("net.core.netdev_max_backlog");
    p.kept.leave_sysctl = true;
    assert!(offered(&o, &p).contains(&("kept.leave_sysctl".into(), vec!["net.core.netdev_max_backlog".into()])));
    p.kept.leave_sysctl = false;
    p.kernel = ncm_api::KernelSettings::default();
    let steps = plan_all(&o, &p);
    assert_eq!(steps.len(), 2, "{}", steps.join("\n"));
    assert!(steps[0].contains("netdev_max_backlog = 2000") && !steps[0].contains("somaxconn"), "{}", steps[0]);
}
