//! Time zones: two zones count as the same when their current rules are the
//! same (the POSIX TZ string at the end of their tzdata file). DSM offers
//! groups, e.g. "Amsterdam, Berlin, Rome, Stockholm, Vienna" and writes
//! `Europe/Amsterdam`; for a user in Berlin that is the same today.

use ncm_api::SystemFacts;

/// Whether `a` and `b` are the same zone today.
pub fn same(a: &str, b: &str, facts: &SystemFacts) -> bool {
    if a == b {
        return true;
    }
    match (facts.timezone_rules.get(a), facts.timezone_rules.get(b)) {
        (Some(x), Some(y)) => !x.is_empty() && x == y,
        _ => false,
    }
}

/// The POSIX TZ string at the end of a tzdata (TZif v2+) file.
pub fn rule_of_tzif(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(b"TZif") || bytes.len() < 6 {
        return None;
    }
    let text = bytes.strip_suffix(b"\n")?;
    let start = text.iter().rposition(|b| *b == b'\n')? + 1;
    let rule = std::str::from_utf8(&text[start..]).ok()?;
    (!rule.is_empty() && rule.len() < 80 && rule.chars().all(|c| c.is_ascii_graphic())).then(|| rule.to_string())
}

/// The zones of DSM's group: the city names of its label as IANA zones in
/// the same region as `primary` (e.g. `Europe/…`), the primary first.
pub fn group_zones(label: &str, primary: &str, exists: impl Fn(&str) -> bool) -> Vec<String> {
    let mut out = vec![primary.to_string()];
    let region = primary.split_once('/').map(|(r, _)| r).unwrap_or_default();
    let cities = label.split_once(')').map(|(_, rest)| rest).unwrap_or(label);
    for city in cities.split(',') {
        let name = city.trim().replace(' ', "_");
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            continue;
        }
        let zone = format!("{region}/{name}");
        if !out.contains(&zone) && exists(&zone) {
            out.push(zone);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> SystemFacts {
        let mut f = SystemFacts::default();
        for z in ["Europe/Amsterdam", "Europe/Berlin", "Europe/Vienna"] {
            f.timezone_rules.insert(z.into(), "CET-1CEST,M3.5.0,M10.5.0/3".into());
        }
        f.timezone_rules.insert("Europe/London".into(), "GMT0BST,M3.5.0/1,M10.5.0".into());
        f
    }

    #[test]
    fn zones_with_the_same_rules_are_the_same() {
        let f = facts();
        assert!(same("Europe/Berlin", "Europe/Amsterdam", &f));
        assert!(same("Europe/Berlin", "Europe/Berlin", &SystemFacts::default()));
        assert!(!same("Europe/Berlin", "Europe/London", &f));
        // Unknown rules: only the same name counts.
        assert!(!same("Europe/Berlin", "Europe/Paris", &f));
    }

    #[test]
    fn reads_the_rule_at_the_end() {
        let mut file = b"TZif2\0\0\0binary\0data\n".to_vec();
        file.extend_from_slice(b"CET-1CEST,M3.5.0,M10.5.0/3\n");
        assert_eq!(rule_of_tzif(&file).as_deref(), Some("CET-1CEST,M3.5.0,M10.5.0/3"));
        assert_eq!(rule_of_tzif(b"not a zone"), None);
    }

    #[test]
    fn dsm_group_becomes_iana_zones() {
        let zones = group_zones("(GMT+01:00) Amsterdam, Berlin, Rome, Stockholm, Vienna", "Europe/Amsterdam", |_| true);
        assert_eq!(zones, ["Europe/Amsterdam", "Europe/Berlin", "Europe/Rome", "Europe/Stockholm", "Europe/Vienna"]);
        let only = group_zones("(GMT-05:00) Eastern Time (US & Canada)", "America/New_York", |_| true);
        assert_eq!(only, ["America/New_York"]);
    }
}
