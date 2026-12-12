//! Package Center's package sources: whether SynoCommunity is one of them,
//! and adding it when the user asks for it.

use serde_json::{Value, json};

use super::sys;

const API: &str = "SYNO.Core.Package.Feed";
const NAME: &str = "SynoCommunity";
const HOST: &str = "packages.synocommunity.com";
const URL: &str = "https://packages.synocommunity.com/";

/// Whether a source is SynoCommunity, however the user wrote the address or
/// named it. DSM takes `https://host` and `https://host/` for two sources,
/// so the host decides.
fn is_synocommunity(feed: &str) -> bool {
    let rest = feed.trim().split_once("://").map_or(feed.trim(), |(_, r)| r);
    let host = rest.split(['/', '?', '#', ':']).next().unwrap_or_default();
    host.eq_ignore_ascii_case(HOST)
}

/// Looks for SynoCommunity in DSM's list of sources.
fn contains_synocommunity(list: &Value) -> Option<bool> {
    let items = list.get("items")?.as_array()?;
    Some(items.iter().filter_map(|i| i.get("feed").and_then(Value::as_str)).any(is_synocommunity))
}

/// `None` when DSM does not answer.
pub fn synocommunity_added() -> Option<bool> {
    contains_synocommunity(&sys::webapi(API, "list", 1, &[]).ok()?)
}

/// Adds SynoCommunity unless it is there already.
pub fn add_synocommunity() -> Result<Value, String> {
    if synocommunity_added() == Some(true) {
        return Ok(json!({ "added": false }));
    }
    // DSM wants the entry as JSON inside a string.
    let entry = json!({ "name": NAME, "feed": URL }).to_string();
    sys::webapi(API, "add", 1, &[("list", Value::String(entry))]).map_err(|e| format!("package-source-failed: {e}"))?;
    match synocommunity_added() {
        Some(true) => Ok(json!({ "added": true })),
        _ => Err("package-source-failed: not in the list afterwards".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_decides() {
        for yes in [
            "https://packages.synocommunity.com/",
            "https://packages.synocommunity.com",
            "http://packages.synocommunity.com/",
            "HTTPS://Packages.SynoCommunity.com:443/x?y",
            " packages.synocommunity.com ",
        ] {
            assert!(is_synocommunity(yes), "{yes}");
        }
        for no in
            ["", "https://synocommunity.com.example.test/", "https://example.test/packages.synocommunity.com", "https://spk.example.test/"]
        {
            assert!(!is_synocommunity(no), "{no}");
        }
    }

    #[test]
    fn reads_the_list_of_dsm() {
        let list = |feed: &str| json!({ "items": [{ "feed": feed, "name": "Mine" }], "total": 1 });
        assert_eq!(contains_synocommunity(&list("https://packages.synocommunity.com")), Some(true));
        assert_eq!(contains_synocommunity(&list("https://spk.example.test/")), Some(false));
        assert_eq!(contains_synocommunity(&json!({ "items": [], "total": 0 })), Some(false));
        assert_eq!(contains_synocommunity(&Value::Null), None);
    }
}
