//! The ini files PHP's command line reads, and what the manager's own file
//! adds to them.
//!
//! PHP reads `php.ini` and then every `*.ini` of `conf.d` by name; the last
//! file that sets a value wins. Users often have a file of their own there.
//! The manager never changes it: its own file holds only what the others do
//! not set already, and a preview names the value it replaces and the file
//! that value comes from.

use std::collections::BTreeMap;

use ncm_api::{CliIni, Difference, Observed, Profile, SystemFacts};

use super::guard;
use super::php::{CLI_INI_NAME, cli_values, render_cli_ini};
use crate::units::parse_size;

/// Synology's files in `conf.d`: every NAS has its own.
const SYNOLOGY: &[&str] = &["extension.ini", "timezone.ini"];

/// The extensions the manager loads for `occ` and `cron.php`.
pub const EXTENSIONS: &[&str] = &["apcu", "redis"];

/// Reads one ini file: the settings the manager knows, and the extensions it
/// loads. Sections are headings only, except `[PATH=…]` and `[HOST=…]`,
/// which never apply to the command line.
pub fn parse(file: &str, text: &str) -> CliIni {
    let mut out = CliIni { file: file.into(), ..CliIni::default() };
    let mut elsewhere = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with([';', '#']) {
            continue;
        }
        if let Some(section) = line.strip_prefix('[') {
            let s = section.to_ascii_uppercase();
            elsewhere = s.starts_with("PATH=") || s.starts_with("HOST=");
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| !elsewhere) else { continue };
        let (key, value) = (key.trim(), unquoted(value));
        if key == "extension" {
            let name = value.rsplit('/').next().unwrap_or_default().trim_end_matches(".so").to_string();
            if !name.is_empty() && !out.extensions.contains(&name) {
                out.extensions.push(name);
            }
        } else if guard::php_key_allowed(key) && value.len() <= 256 {
            out.values.insert(key.into(), value);
        }
    }
    out
}

/// A value without its quotes or the comment behind it.
fn unquoted(value: &str) -> String {
    let v = value.trim();
    for quote in ['"', '\''] {
        if let Some((inner, _)) = v.strip_prefix(quote).and_then(|rest| rest.split_once(quote)) {
            return inner.to_string();
        }
    }
    v.split(';').next().unwrap_or_default().trim().to_string()
}

/// The value in effect and the file it comes from.
pub fn effective<'a>(files: &'a [CliIni], key: &str) -> Option<(&'a str, &'a str)> {
    files.iter().rev().find_map(|f| f.values.get(key).map(|v| (v.as_str(), f.file.as_str())))
}

fn truth(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "1" | "on" | "yes" | "true" => Some(true),
        "0" | "off" | "no" | "false" | "none" | "" => Some(false),
        _ => None,
    }
}

/// Whether two values of a setting mean the same.
pub fn same(key: &str, a: &str, b: &str, facts: &SystemFacts) -> bool {
    a == b
        || (key == "date.timezone" && crate::tz::same(a, b, facts))
        || (key != "date.timezone" && parse_size(a).is_some() && parse_size(a) == parse_size(b))
        || truth(a).is_some_and(|x| truth(b) == Some(x))
}

/// Whether a value found in another file does what the manager wants:
/// more shared memory or a longer timeout is as good. The memory limit is
/// the user's own choice and has to be the one of the target.
fn fits(key: &str, found: &str, wanted: &str, facts: &SystemFacts) -> bool {
    same(key, found, wanted, facts)
        || (matches!(key, "apc.shm_size" | "default_socket_timeout")
            && parse_size(found).zip(parse_size(wanted)).is_some_and(|(f, w)| f >= w))
}

/// What the manager's file will hold and what changes with it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliPlan {
    /// The whole file; empty when there is nothing to write.
    pub content: String,
    /// Values that are different afterwards, each with the file the value
    /// before came from.
    pub changes: Vec<Difference>,
    /// A file PHP reads after the manager's sets a value otherwise.
    pub overridden: bool,
}

/// The manager's file for the target `p`. `own` is its text now. With
/// `only`, just these settings change (`extension` stands for the
/// extensions); lines the file has for others stay.
///
/// Another file is asked without looking at the manager's own one, so a
/// value does not go and come back with every plan. A line the file holds
/// already stays, also when another file says the same.
pub fn plan(p: &Profile, o: &Observed, facts: &SystemFacts, own: &str, only: Option<&[String]>) -> CliPlan {
    let files = o.php_cli_files.as_deref().unwrap_or_default();
    let mine = parse(CLI_INI_NAME, own);
    let others: Vec<CliIni> = files.iter().filter(|f| f.file != CLI_INI_NAME).cloned().collect();
    // `php.ini` belongs to the PHP package: shown as a source, not relied on.
    let users: Vec<CliIni> = others.iter().filter(|f| f.file != "php.ini").cloned().collect();
    let after = |key: &str| effective(&users, key).filter(|(_, file)| *file > CLI_INI_NAME);
    let allowed = |key: &str| only.is_none_or(|list| list.iter().any(|k| k == key));
    let wanted = cli_values(p);
    let mut out = CliPlan::default();
    let mut values = BTreeMap::new();
    let keys: std::collections::BTreeSet<&String> = wanted.keys().chain(mine.values.keys()).collect();
    for key in keys {
        let held = mine.values.get(key).filter(|v| guard::php_setting(key, v).is_ok());
        let new = match (wanted.get(key), held) {
            (_, held) if !allowed(key) => held.cloned(),
            (None, _) => None,
            (Some(w), Some(h)) if same(key, h, w, facts) => Some(h.clone()),
            (Some(w), _) if effective(&users, key).is_some_and(|(v, _)| fits(key, v, w, facts)) => None,
            (Some(_), _) if after(key).is_some() => {
                out.overridden = true;
                None
            }
            (Some(w), _) => Some(w.clone()),
        };
        let before = after(key).or_else(|| mine.values.get(key).map(|v| (v.as_str(), CLI_INI_NAME))).or_else(|| effective(&others, key));
        let then = after(key).map(|(v, _)| v).or(new.as_deref()).or_else(|| effective(&others, key).map(|(v, _)| v));
        if before.map(|(v, _)| v) != then && !before.zip(then).is_some_and(|((b, _), t)| same(key, b, t, facts)) {
            out.changes.push(Difference {
                name: key.clone(),
                current: before.map(|(v, _)| v.to_string()).filter(|v| !v.is_empty()),
                wanted: then.unwrap_or_default().to_string(),
                source: before.map(|(_, file)| file.to_string()),
            });
        }
        if let Some(v) = new {
            values.insert(key.clone(), v);
        }
    }
    // An extension another file loads already is not loaded twice ("Module
    // already loaded" on every run); one that is built in neither.
    let elsewhere = |e: &str| users.iter().any(|f| f.extensions.iter().any(|x| x == e));
    let loaded = |e: &str| o.php_extensions_cli.iter().any(|x| x == e);
    let held = |e: &str| mine.extensions.iter().any(|x| x == e);
    let extensions: Vec<&str> =
        EXTENSIONS.iter().copied().filter(|e| !elsewhere(e) && (held(e) || (allowed("extension") && !loaded(e)))).collect();
    let added: Vec<&str> = extensions.iter().copied().filter(|e| !loaded(e)).collect();
    if !added.is_empty() {
        out.changes.insert(0, Difference { name: "extension".into(), wanted: added.join(", "), ..Difference::default() });
    }
    if !values.is_empty() || !extensions.is_empty() || !own.is_empty() {
        out.content = render_cli_ini(&extensions, &values);
    }
    out
}

/// The text without the extensions other files load: for a file that was
/// made without knowing them (a new installation, another NAS).
pub fn without_loaded(text: &str, files: &[CliIni]) -> String {
    let elsewhere: Vec<&String> = files.iter().filter(|f| f.file != CLI_INI_NAME).flat_map(|f| &f.extensions).collect();
    text.lines()
        .filter(|l| {
            let loads = l.strip_prefix("extension = ").and_then(|e| e.strip_suffix(".so"));
            loads.is_none_or(|e| !elsewhere.iter().any(|x| *x == e))
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

/// The manager's file for a move: what the user's own files add for `occ`
/// comes along, as they stay on the old NAS. Synology's files do not.
pub fn for_move(own: &str, files: &[CliIni]) -> String {
    let mine = parse(CLI_INI_NAME, own);
    let users: Vec<CliIni> =
        files.iter().filter(|f| f.file != CLI_INI_NAME && f.file != "php.ini" && !SYNOLOGY.contains(&f.file.as_str())).cloned().collect();
    let known = cli_values(&Profile::default());
    let mut values: BTreeMap<String, String> = mine.values.clone();
    for key in known.keys().map(String::as_str).chain(["date.timezone"]) {
        if let Some((v, file)) = effective(&users, key)
            && (file > CLI_INI_NAME || !mine.values.contains_key(key))
            && guard::php_setting(key, v).is_ok()
        {
            values.insert(key.into(), v.into());
        }
    }
    let extensions: Vec<&str> = EXTENSIONS
        .iter()
        .copied()
        .filter(|e| mine.extensions.iter().chain(users.iter().flat_map(|f| &f.extensions)).any(|x| x == e))
        .collect();
    if values == mine.values && extensions.len() == mine.extensions.len() || (values.is_empty() && extensions.is_empty()) {
        return own.to_string();
    }
    render_cli_ini(&extensions, &values)
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str =
        "extension = apcu.so\nextension = redis.so\n\n[apc]\napc.shm_size = 1G\napc.enable_cli = 1\n\n[core]\nmemory_limit = 20G\n";

    fn facts() -> SystemFacts {
        let mut f = SystemFacts { timezone: "Europe/Amsterdam".into(), memory_mb: 20480, ..SystemFacts::default() };
        for z in ["Europe/Amsterdam", "Europe/Berlin"] {
            f.timezone_rules.insert(z.into(), "CET-1CEST,M3.5.0,M10.5.0/3".into());
        }
        f
    }

    /// The three files of the NAS this was made for.
    fn nas() -> Observed {
        Observed {
            php_cli_files: Some(vec![
                parse(
                    "php.ini",
                    "memory_limit = 128M\ndefault_socket_timeout = 60\napc.enable_cli = 0\napc.shm_size = 32M\nopcache.enable_cli = 0\n",
                ),
                parse("extension.ini", "extension = curl.so\nextension = intl.so\n"),
                parse("timezone.ini", "date.timezone = Europe/Amsterdam\n"),
                parse("user_settings.ini", USER),
            ]),
            php_extensions_cli: ["curl", "intl", "apcu", "redis"].map(String::from).to_vec(),
            ..Observed::default()
        }
    }

    fn target() -> Profile {
        let mut p = Profile::default();
        p.php.cli_memory_limit = "2G".into();
        p.php.apcu_shm_size = "513M".into();
        p.php.timezone = "Europe/Berlin".into();
        p.php.default_socket_timeout = 3600;
        p
    }

    #[test]
    fn reads_ini_files_as_php_does() {
        let f = parse(
            "x.ini",
            "; memory_limit = 1G\n# memory_limit = 2G\n[core]\nmemory_limit=3G ; note\nmemory_limit = \"4G\" ; last wins\n\
             date.timezone = 'Europe/Berlin'\nopcache.enable_cli = On\nextension=apcu\nextension = \"/usr/lib/redis.so\"\n\
             mysqli.default_pw = topsecret\nbroken line\n[PATH=/volume1]\nmemory_limit = 9G\n[apc]\napc.ttl = 5\n",
        );
        assert_eq!(f.values["memory_limit"], "4G");
        assert_eq!((f.values["date.timezone"].as_str(), f.values["apc.ttl"].as_str()), ("Europe/Berlin", "5"));
        assert_eq!(f.extensions, ["apcu", "redis"]);
        // Unknown settings, such as passwords, are never read.
        assert!(!format!("{f:?}").contains("topsecret"));
    }

    #[test]
    fn names_what_it_replaces_and_repeats_nothing() {
        let (o, p) = (nas(), target());
        let plan = plan(&p, &o, &facts(), "", None);
        let memory = plan.changes.iter().find(|d| d.name == "memory_limit").unwrap();
        assert_eq!(
            (memory.current.as_deref(), memory.wanted.as_str(), memory.source.as_deref()),
            (Some("20G"), "2G", Some("user_settings.ini"))
        );
        // Already there: the extensions, APCu and a zone with the same rules.
        for line in ["extension", "apc.enable_cli", "apc.shm_size", "date.timezone"] {
            assert!(!plan.content.lines().any(|l| l.starts_with(line)), "{line}: {}", plan.content);
            assert!(!plan.changes.iter().any(|d| d.name == line), "{line}: {:?}", plan.changes);
        }
        assert!(plan.content.contains("memory_limit = 2G\n") && !plan.overridden);
        let timeout = plan.changes.iter().find(|d| d.name == "default_socket_timeout").unwrap();
        assert_eq!((timeout.current.as_deref(), timeout.source.as_deref()), (Some("60"), Some("php.ini")));
    }

    #[test]
    fn a_second_plan_changes_nothing() {
        let p = target();
        let mut o = nas();
        let first = plan(&p, &o, &facts(), "", None);
        o.php_cli_files.as_mut().unwrap().push(parse(CLI_INI_NAME, &first.content));
        let again = plan(&p, &o, &facts(), &first.content, None);
        assert_eq!((again.content.as_str(), again.changes.len()), (first.content.as_str(), 0));
        // Lines of an older version that the user's file repeats stay too.
        let full = crate::config::php::cli_ini(&p);
        o.php_cli_files.as_mut().unwrap().pop();
        o.php_cli_files.as_mut().unwrap().push(parse(CLI_INI_NAME, &full));
        let kept = plan(&p, &o, &facts(), &full, None);
        assert!(kept.content.contains("apc.enable_cli = 1") && kept.changes.is_empty(), "{kept:?}");
        // Without the user's file the next plan brings everything.
        o = nas();
        o.php_cli_files.as_mut().unwrap().retain(|f| f.file != "user_settings.ini");
        o.php_extensions_cli.truncate(2);
        let all = plan(&p, &o, &facts(), &first.content, None);
        for line in ["extension = apcu.so", "extension = redis.so", "apc.enable_cli = 1", "apc.shm_size = 513M"] {
            assert!(all.content.contains(line), "{line}: {}", all.content);
        }
        assert_eq!(all.changes[0].wanted, "apcu, redis");
    }

    #[test]
    fn a_single_improvement_writes_its_value_only() {
        let (o, p) = (nas(), target());
        let only = ["memory_limit".to_string()];
        let one = plan(&p, &o, &facts(), "", Some(&only));
        assert_eq!(one.content.lines().filter(|l| !l.starts_with(';')).collect::<Vec<_>>(), ["memory_limit = 2G"]);
        assert_eq!(one.changes.len(), 1);
        // Lines for other settings stay as they are.
        let own = "extension = redis.so\ndefault_socket_timeout = 900\n";
        let mut bare = nas();
        bare.php_cli_files = Some(vec![parse(CLI_INI_NAME, own)]);
        let kept = plan(&p, &bare, &facts(), own, Some(&only));
        assert!(kept.content.contains("default_socket_timeout = 900") && kept.content.contains("extension = redis.so"), "{kept:?}");
        // Nothing to write at all: no empty file.
        assert_eq!(plan(&p, &o, &facts(), "", Some(&[])), CliPlan::default());
    }

    #[test]
    fn a_later_file_wins_and_is_told() {
        let mut o = nas();
        o.php_cli_files.as_mut().unwrap().push(parse("zzz.ini", "memory_limit = 512M\n"));
        let later = plan(&target(), &o, &facts(), "", None);
        assert!(later.overridden && !later.content.contains("memory_limit"), "{later:?}");
        assert!(!later.changes.iter().any(|d| d.name == "memory_limit"));
    }

    #[test]
    fn the_users_values_move_along() {
        let files = nas().php_cli_files.unwrap();
        let first = plan(&target(), &nas(), &facts(), "", None).content;
        let moved = for_move(&first, &files);
        for line in ["extension = apcu.so", "extension = redis.so", "apc.enable_cli = 1", "apc.shm_size = 1G", "memory_limit = 2G"] {
            assert!(moved.contains(line), "{line}: {moved}");
        }
        guard::php_cli_ini(&moved).unwrap();
        // Never set up by the manager: the user's values come along as well.
        assert!(for_move("", &files).contains("memory_limit = 20G"));
        assert!(!for_move("", &files).contains("date.timezone"));
        // Only Synology's files: nothing to bring.
        assert_eq!(for_move("", &files[..3]), "");
        let full = crate::config::php::cli_ini(&target());
        assert_eq!(for_move(&full, &files[..3]), full);
        // Where another file loads them, they are not loaded twice.
        let there = without_loaded(&moved, &files);
        assert!(!there.contains("extension") && there.contains("memory_limit = 2G"));
    }
}
