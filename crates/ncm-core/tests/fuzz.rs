//! Property tests ("fuzzing" on stable Rust): random input must never make
//! the parsers panic, the masking must never let a secret through, and the
//! helper's checks must never accept a path or command outside its rules.

use ncm_core::config::{blocks, nginx};
use ncm_core::protocol::{ComposeAction, CronSpec, InstanceRef, ManagedFile, Request, precheck};
use ncm_core::secrets::{Canaries, mask_and_shorten, mask_line};
use ncm_core::{logs, units, validate};
use proptest::prelude::*;

fn any_text() -> impl Strategy<Value = String> {
    prop_oneof![".{0,300}", "[ -~]{0,200}", "[/a-z0-9._@:-]{0,120}"]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, .. ProptestConfig::default() })]

    #[test]
    fn parsers_never_panic(text in any_text()) {
        let _ = units::parse_size(&text);
        let _ = units::valid_quota(&text);
        let _ = validate::valid_hostname(&text);
        let _ = validate::valid_volume_path(&text);
        let _ = validate::valid_timezone(&text);
        let _ = ncm_core::versions::major_minor(&text);
        let _ = ncm_core::versions::parse_versioncheck(&text);
        let _ = ncm_core::config::php::suspicious_open_basedir(&text);
        let _ = ncm_core::config::sysctl::parse(&text);
        let _ = nginx::braces_balanced(&text);
        let _ = nginx::unsafe_directives(&text);
        let _ = blocks::extract(&text, "#");
        let mut groups = std::collections::HashMap::new();
        for source in [logs::Source::Nextcloud, logs::Source::Apache, logs::Source::Nginx, logs::Source::PhpFpm] {
            logs::summarize(source, &[text.as_str()], &logs::Reading::default(), &mut groups);
        }
        let _ = logs::finish(groups, 10);
    }

    #[test]
    fn masking_hides_addresses_and_mails(user in "[a-z]{3,10}", host in "[a-z]{3,12}", tld in prop::sample::select(vec!["com", "de", "net", "org", "io"]), a in 1u8..=223, b in 0u8..=255, c in 0u8..=255, d in 1u8..=254, filler in "[ a-zA-Z]{0,40}") {
        let domain = format!("{host}.example.{tld}");
        let ip = format!("{a}.{b}.{c}.{d}");
        let mail = format!("{user}@{domain}");
        let line = format!("{filler} login {mail} from {ip} via https://{domain}/x {filler}");
        let masked = mask_line(&line);
        prop_assert!(!masked.contains(&ip), "{masked}");
        prop_assert!(!masked.contains(&mail), "{masked}");
        prop_assert!(!masked.contains(&domain), "{masked}");
    }

    #[test]
    fn shortening_never_reveals_a_masked_name(host in "[a-z]{20,60}", cut in 5usize..80) {
        let line = format!("upstream {host}.example.net timed out");
        let short = mask_and_shorten(&line, cut);
        let mut canaries = Canaries::default();
        canaries.add(&format!("{host}.example.net"));
        canaries.add(&host[..10]);
        prop_assert!(canaries.found_in(&short).is_empty(), "{short}");
    }

    #[test]
    fn blocks_are_idempotent(original in "[ -~\n]{0,200}", body in "[a-z0-9 =._\n]{1,80}") {
        let once = blocks::replace(&original, "#", &body);
        let twice = blocks::replace(&once, "#", &body);
        prop_assert_eq!(&once, &twice);
        let removed = blocks::replace(&once, "#", "");
        prop_assert!(!removed.contains(blocks::BEGIN));
    }

    #[test]
    fn helper_refuses_paths_outside_volumes(path in any_text()) {
        let instance = InstanceRef { kind: ncm_api::InstanceKind::Native, path: path.clone(), container: String::new(), php: "8.4".into() };
        if precheck(&Request::Observe { instance, deep: false }).is_ok() {
            prop_assert!(path.starts_with("/volume"));
            prop_assert!(!path.contains(".."));
            prop_assert!(!path.contains('\n'));
        }
        if precheck(&Request::Compose { project: path.clone(), action: ComposeAction::Up }).is_ok() {
            prop_assert!(path.starts_with("/volume") && !path.contains(".."));
        }
        if precheck(&Request::ReadFile { file: ManagedFile::NginxUserConf { service: path.clone() } }).is_ok() {
            prop_assert!(nginx::valid_service_id(&path));
        }
    }

    #[test]
    fn helper_refuses_commands_outside_the_list(first in "[a-z:_-]{1,30}", rest in prop::collection::vec(any_text(), 0..4)) {
        let mut args = vec![first.clone()];
        args.extend(rest);
        let instance = InstanceRef { kind: ncm_api::InstanceKind::Native, path: "/volume1/web/nextcloud".into(), container: String::new(), php: "8.4".into() };
        if precheck(&Request::Occ { instance, args: args.clone() }).is_ok() {
            prop_assert!(ncm_core::config::nextcloud::ALLOWED_COMMANDS.contains(&first.as_str()));
            prop_assert!(args.iter().all(|a| !a.contains('\n')));
        }
    }

    #[test]
    fn cron_tasks_only_run_cron(command in any_text(), user in prop::sample::select(vec!["http", "root", "admin"])) {
        let spec = CronSpec { name: "Nextcloud cron (x)".into(), user: user.into(), command: command.clone(), interval_minutes: 5, mail_on_error: true };
        if precheck(&Request::CronTask { spec }).is_ok() {
            prop_assert!(command.ends_with("cron.php"));
            prop_assert!(!command.contains(';') && !command.contains('|') && !command.contains('`') && !command.contains('$'));
        }
    }

    #[test]
    fn requests_survive_json(text in any_text()) {
        // Random JSON-ish input either fails to parse or passes the prechecks safely.
        if let Ok(r) = serde_json::from_str::<Request>(&text) {
            let _ = precheck(&r);
        }
    }

    #[test]
    fn generated_nginx_rules_stay_safe(upload in prop::sample::select(vec!["512M", "16G", "0", "-1", "100G"]), timeout in 30u32..7200, hsts in any::<bool>()) {
        let mut p = ncm_api::Profile::default();
        p.php.upload_max_filesize = upload.into();
        p.web.timeout_seconds = timeout;
        p.web.hsts = hsts;
        let conf = nginx::native_user_conf(&p, "/run/php-fpm/php-00000000-0000-0000-0000-000000000000.sock");
        prop_assert!(nginx::braces_balanced(&conf));
        prop_assert!(nginx::unsafe_directives(&conf).is_empty());
    }

    #[test]
    fn guards_never_panic(text in any_text()) {
        use ncm_core::config::guard;
        let _ = guard::php_cli_ini(&text);
        let _ = guard::apache_block(&text);
        let _ = guard::nginx_user_conf(&text);
        let _ = guard::sysctl_block(&text);
        let _ = guard::mariadb_cnf(&text);
        let _ = guard::redis_conf(&text);
        let _ = guard::compose_env(&text);
        let _ = guard::compose_yaml(&text);
        let _ = guard::open_basedir_part(&text);
        let _ = guard::php_setting("memory_limit", &text);
        let _ = guard::php_setting("session.save_path", &text);
    }

    #[test]
    fn php_values_never_carry_code(key in prop::sample::select(vec!["memory_limit", "date.timezone", "session.save_path", "mysqli.default_socket", "opcache.jit", "pm.max_children"]), value in any_text()) {
        if ncm_core::config::guard::php_setting(key, &value).is_ok() {
            let inner = value.trim_matches('"');
            prop_assert!(!inner.contains(['"', '$', ';', '\n', '`', '{', '\\']), "{value}");
            prop_assert!(!inner.to_ascii_lowercase().ends_with(".so"));
            prop_assert!(!inner.contains(".."));
            prop_assert!(!inner.contains("://") || key == "session.save_path");
        }
    }

    #[test]
    fn generated_files_pass_the_guards(
        memory in prop::sample::select(vec!["512M", "1G", "2G", "-1"]),
        workers in 32u32..512,
        timeout in 30u32..7200,
        backlog in 128u32..65535,
        binlog in any::<bool>(),
        slow in any::<bool>(),
        sessions in any::<bool>(),
        socket in any::<bool>(),
        tz in prop::sample::select(vec!["", "UTC", "Europe/Berlin", "America/Argentina/Buenos_Aires"]),
        docker in any::<bool>(),
        cache in prop::sample::select(vec![ncm_api::CacheKind::RedisContainer, ncm_api::CacheKind::RedisPackage, ncm_api::CacheKind::ApcuOnly]),
    ) {
        use ncm_core::config::{apache, compose, guard, mariadb, php, redis};
        use ncm_core::protocol::{BlockFile, ManagedFile};
        let mut p = ncm_api::Profile { hostname: "cloud.example.com".into(), ..ncm_api::Profile::default() };
        p.php.memory_limit = memory.into();
        p.php.cli_memory_limit = memory.into();
        p.web.max_request_workers = workers;
        p.web.timeout_seconds = timeout;
        p.cache.tcp_backlog = backlog;
        p.cache.kind = cache;
        p.cache.socket = socket;
        p.database.socket = socket;
        p.database.binlog = binlog;
        p.database.slow_log = slow;
        p.php.sessions_in_redis = sessions;
        p.php.timezone = tz.into();
        p.database.timezone = tz.into();
        if docker {
            p.runtime.kind = ncm_api::RuntimeKind::Docker;
        }
        let facts = ncm_api::SystemFacts { interfaces: vec!["eth0".into(), "ovs_bond0".into()], ..ncm_api::SystemFacts::default() };
        let project = p.paths.project.clone();
        let checks = [
            guard::managed_file(&ManagedFile::PhpCliIni { php: "8.4".into() }, &php::cli_ini(&p)),
            guard::php_profile(&php::web_station_profile(&p, &facts, None, 13)),
            guard::managed_file(&ManagedFile::Compose { project: project.clone() }, &compose::native_services(&p)),
            guard::managed_file(&ManagedFile::Compose { project: project.clone() }, &compose::docker_services(&p, 18080)),
            guard::managed_file(&ManagedFile::ComposeEnv { project: project.clone() }, &compose::env_file(&p)),
            guard::managed_file(&ManagedFile::MariadbCnf { project: project.clone() }, &mariadb::server_cnf(&p, Some("/run/mysqld/mysqld.sock"))),
            guard::managed_file(&ManagedFile::RedisConf { project: project.clone() }, &redis::redis_conf(&p, (!docker).then_some("/run/redis"))),
            guard::managed_file(&ManagedFile::NginxUserConf { service: String::new() }, &nginx::native_user_conf(&p, "/run/php-fpm/php-00000000-0000-0000-0000-000000000000.sock")),
            guard::block_file(BlockFile::ApacheUserConf, &apache::user_conf_block(&p)),
        ];
        for (n, c) in checks.iter().enumerate() {
            prop_assert!(c.is_ok(), "{n}: {c:?}");
        }
    }

    #[test]
    fn injected_lines_are_refused(
        line in prop::sample::select(vec![
            "Include /etc/shadow",
            "LoadModule x /tmp/x.so",
            "ErrorLog \"|/bin/sh\"",
            "include /etc/shadow;",
            "alias /;",
            "auto_prepend_file = /tmp/x.php",
            "allow_url_include = 1",
            "kernel.core_pattern = |/tmp/x",
            "plugin_load_add = x.so",
            "[mysqld_safe]",
            "loadmodule /tmp/x.so",
            "dir /etc",
            "COMPOSE_FILE=/tmp/x.yaml",
        ]),
        at in 0usize..40,
    ) {
        use ncm_core::config::{apache, compose, guard, mariadb, php, redis};
        use ncm_core::protocol::{BlockFile, ManagedFile};
        let p = ncm_api::Profile::default();
        let insert = |text: String| {
            let mut lines: Vec<&str> = text.lines().collect();
            let pos = at.min(lines.len());
            lines.insert(pos, line);
            lines.join("\n") + "\n"
        };
        let project = p.paths.project.clone();
        let results = [
            guard::managed_file(&ManagedFile::PhpCliIni { php: "8.4".into() }, &insert(php::cli_ini(&p))),
            guard::block_file(BlockFile::ApacheUserConf, &insert(apache::user_conf_block(&p))),
            guard::managed_file(&ManagedFile::MariadbCnf { project: project.clone() }, &insert(mariadb::server_cnf(&p, None))),
            guard::managed_file(&ManagedFile::RedisConf { project: project.clone() }, &insert(redis::redis_conf(&p, Some("/run/redis")))),
            guard::managed_file(&ManagedFile::ComposeEnv { project }, &insert(compose::env_file(&p))),
            guard::block_file(BlockFile::Sysctl, &insert("vm.overcommit_memory = 1\n".into())),
        ];
        for (n, r) in results.iter().enumerate() {
            prop_assert!(r.is_err(), "{n}: {line}");
        }
    }

    #[test]
    fn redis_roles_never_touch_other_keys(local in any::<bool>(), distributed in any::<bool>(), locking in any::<bool>(), sessions in any::<bool>(), kind in 0u8..4, db in 0u32..16) {
        use ncm_api::{CacheKind, Profile};
        let mut p = Profile::default();
        p.cache.kind = [CacheKind::RedisContainer, CacheKind::RedisPackage, CacheKind::RedisExternal, CacheKind::ApcuOnly][kind as usize];
        p.cache.external.host = "cache.example.com".into();
        (p.cache.local_in_redis, p.cache.distributed, p.cache.locking, p.php.sessions_in_redis, p.cache.dbindex) = (local, distributed, locking, sessions, db);
        let mut current = std::collections::BTreeMap::new();
        for k in ["memcache.local", "memcache.distributed", "memcache.locking", "dbpassword", "secret", "datadirectory"] {
            current.insert(k.to_string(), serde_json::json!("x"));
        }
        current.insert("redis".to_string(), serde_json::json!({"host": "/x.sock", "password": "***"}));
        for key in ncm_core::config::nextcloud::unwanted_system(&p, &current, true) {
            prop_assert!(key[0] == "redis" || key[0].starts_with("memcache."), "{key:?}");
        }
        for (key, _, _) in ncm_core::config::nextcloud::cache_system(&p) {
            prop_assert!(key[0] == "redis" || key[0].starts_with("memcache."), "{key:?}");
        }
        // The session URL always passes the helper's own check.
        let session = ncm_core::config::php::redis_session_path(&p);
        if !session.is_empty() {
            prop_assert!(ncm_core::config::guard::php_setting("session.save_path", &session).is_ok(), "{session}");
        }
    }

    #[test]
    fn redis_checks_refuse_strange_targets(host in any_text(), port in any::<u16>(), secret in any_text()) {
        let r = Request::RedisCheck {
            instance: InstanceRef { kind: ncm_api::InstanceKind::Native, path: "/volume1/web/nc".into(), container: String::new(), php: "8.4".into() },
            host: host.clone(),
            port,
            secret: Some(secret.clone()),
            dbindex: 0,
        };
        if precheck(&r).is_ok() {
            prop_assert!(["redis_password", "redis_external_password"].contains(&secret.as_str()));
            prop_assert!(!host.contains("synocached") && !host.contains(".."));
        }
    }
}
