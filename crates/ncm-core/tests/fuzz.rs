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
        let _ = nginx::forbidden_directives(&text);
        let _ = blocks::extract(&text, "#");
        let mut groups = std::collections::HashMap::new();
        for source in [logs::Source::Nextcloud, logs::Source::Apache, logs::Source::Nginx, logs::Source::PhpFpm] {
            logs::summarize(source, &[text.as_str()], &mut groups);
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
        prop_assert!(nginx::forbidden_directives(&conf).is_empty());
    }
}
