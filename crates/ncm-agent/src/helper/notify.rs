//! Messages on the DSM desktop (`synodsmnotify`) for the administrators.
//!
//! The texts are the app's own (`ui/texts/<language>/strings`, section
//! `notify`), so DSM shows them in the reader's language. Mail and push go
//! through `synonotify`, whose texts only packages signed by Synology may
//! register (`sysnotify`): Package Center refuses others with error 320.
//! Only the events below exist, with values limited to plain characters.

use std::sync::Mutex;

use super::exec::Run;

const SYNODSMNOTIFY: &str = "/usr/syno/bin/synodsmnotify";
/// The app whose texts DSM looks up, and which a click opens.
const APP: &str = "SYNO.SDS.NCManager.Application";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A package with every secret was made for a passphrase. The helper
    /// says so itself: the agent cannot leave it out.
    PackageMade,
    /// A regular backup was made for the plan's public key.
    BackupMade,
    BackupFailed,
    /// The regular check found something new.
    ProblemsFound,
}

impl Event {
    fn key(self) -> &'static str {
        match self {
            Self::PackageMade => "package_made",
            Self::BackupMade => "backup_made",
            Self::BackupFailed => "backup_failed",
            Self::ProblemsFound => "problems_found",
        }
    }

    fn level(self) -> &'static str {
        match self {
            Self::PackageMade | Self::ProblemsFound => "warn",
            Self::BackupMade => "info",
            Self::BackupFailed => "error",
        }
    }
}

/// A value as it may stand in a message. Without `:` DSM cannot take it
/// for the key of another text.
fn plain(value: &str) -> String {
    value.chars().take(200).map(|c| if c.is_alphanumeric() || " ._-/".contains(c) { c } else { '_' }).collect()
}

fn args(event: Event, name: &str, dir: &str) -> Vec<String> {
    vec![
        "-c".into(),
        APP.into(),
        "-l".into(),
        event.level().into(),
        "@administrators".into(),
        format!("{APP}:app:title"),
        format!("{APP}:notify:{}", event.key()),
        plain(name),
        plain(dir),
    ]
}

/// Sends a message; whether that works never changes what it is about.
pub fn send(event: Event, name: &str, dir: &str) -> bool {
    Run::new(SYNODSMNOTIFY, args(event, name, dir)).timeout(30).run().ok()
}

/// Whether a kind of message may go out: at most one in ten minutes.
fn allowed(last: &Mutex<u64>, now: u64) -> bool {
    let mut last = last.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if now < last.saturating_add(600) {
        return false;
    }
    *last = now;
    true
}

/// A failure the agent reports, at most once in ten minutes.
pub fn backup_failed(name: &str) -> bool {
    static LAST: Mutex<u64> = Mutex::new(0);
    allowed(&LAST, ncm_core::now()) && send(Event::BackupFailed, name, "")
}

/// New problems the agent's regular check found, at most once in ten
/// minutes; the agent tells what was held back with its next check.
pub fn problems(names: &[String], count: u32) -> bool {
    static LAST: Mutex<u64> = Mutex::new(0);
    allowed(&LAST, ncm_core::now()) && send(Event::ProblemsFound, &names.join(" / "), &count.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts of the `notify` section.
    fn texts(strings: &str) -> std::collections::BTreeMap<String, String> {
        let line = regex::Regex::new(r#"^([a-z_]+) = "([^"]+)"$"#).unwrap();
        strings
            .lines()
            .skip_while(|l| *l != "[notify]")
            .skip(1)
            .take_while(|l| !l.starts_with('['))
            .filter(|l| !l.is_empty())
            .map(|l| line.captures(l).map(|c| (c[1].to_string(), c[2].to_string())).unwrap_or_else(|| panic!("{l}")))
            .collect()
    }

    /// DSM refuses a message whose text is missing.
    #[test]
    fn every_event_has_its_texts() {
        let en = texts(include_str!("../../../../packaging/synology/ui/texts/enu/strings"));
        let de = texts(include_str!("../../../../packaging/synology/ui/texts/ger/strings"));
        for (event, values) in [(Event::PackageMade, 2), (Event::BackupMade, 2), (Event::BackupFailed, 1), (Event::ProblemsFound, 2)] {
            for lang in [&en, &de] {
                let text = &lang[event.key()];
                for n in 0..3 {
                    assert_eq!(text.contains(&format!("{{{n}}}")), n < values, "{event:?}: {text}");
                }
            }
        }
        assert_eq!((en.len(), de.len()), (4, 4));
    }

    #[test]
    fn one_message_in_ten_minutes() {
        let last = Mutex::new(0);
        assert!(allowed(&last, 1000));
        assert!(!allowed(&last, 1599));
        assert!(allowed(&last, 1600));
    }

    /// Package Center installs nothing from us that asks for this worker.
    #[test]
    fn the_package_asks_for_no_internal_worker() {
        let conf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/synology/conf");
        assert!(conf.join("privilege").is_file());
        let resource = std::fs::read_to_string(conf.join("resource")).unwrap_or_default();
        assert!(!resource.contains("sysnotify"), "error 320: only for packages signed by Synology");
    }

    #[test]
    fn values_carry_no_markup_and_no_keys() {
        assert_eq!(plain("cloud.example.test"), "cloud.example.test");
        assert_eq!(plain("/volume1/Sicherung Büro"), "/volume1/Sicherung Büro");
        assert_eq!(plain("<a href=\"x\">\n"), "_a href__x___");
        assert_eq!(plain("app:title"), "app_title");
        assert_eq!(plain(&"x".repeat(500)).len(), 200);
        let a = args(Event::PackageMade, "nc", "/volume1/b");
        assert_eq!(
            a[4..],
            [
                "@administrators",
                "SYNO.SDS.NCManager.Application:app:title",
                "SYNO.SDS.NCManager.Application:notify:package_made",
                "nc",
                "/volume1/b"
            ]
        );
    }
}
