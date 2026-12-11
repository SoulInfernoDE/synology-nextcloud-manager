//! IANA time zones of the system (`/usr/share/zoneinfo`, readable by all).

use std::collections::BTreeMap;
use std::path::Path;

const DIR: &str = "/usr/share/zoneinfo";

/// Whether a zone name is a real zone file (no `..`, no absolute paths).
pub fn exists(zone: &str) -> bool {
    ncm_core::validate::valid_timezone(zone) && !zone.contains("..") && Path::new(DIR).join(zone).is_file()
}

/// The current rules of the given zones (unknown ones are left out).
pub fn rules<'a>(zones: impl IntoIterator<Item = &'a str>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for z in zones {
        if z.is_empty() || out.contains_key(z) || !exists(z) {
            continue;
        }
        if let Some(rule) = std::fs::read(Path::new(DIR).join(z)).ok().and_then(|b| ncm_core::tz::rule_of_tzif(&b)) {
            out.insert(z.to_string(), rule);
        }
    }
    out
}

/// Adds the rules of the zones a check compares to the facts.
pub fn with_rules(mut facts: ncm_api::SystemFacts, extra: &[&str]) -> ncm_api::SystemFacts {
    let mut zones: Vec<String> = vec![facts.timezone.clone()];
    zones.extend(facts.timezone_group.iter().cloned());
    zones.extend(extra.iter().map(|z| (*z).to_string()));
    facts.timezone_rules = rules(zones.iter().map(String::as_str));
    facts
}
