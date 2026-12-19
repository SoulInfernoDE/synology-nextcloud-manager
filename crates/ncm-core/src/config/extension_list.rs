//! The list of extensions a PHP package offers in Web Station
//! (`misc/extension_list.json`).
//!
//! Web Station reads it every time its dialog opens, shows exactly these
//! extensions and saves only the ones it shows. Synology's list has no
//! `redis` although the package brings the module, so saving a profile there
//! drops it. The manager adds one entry and leaves the rest of the file as
//! it is, byte for byte; an update of the package brings the original back.

use serde_json::Value;

/// The entry as it stands in the file, in its own notation. Synology's list
/// is in English only.
const ENTRY: &str = "\t\"redis\": {\n\t\t\"enable_default\": true,\n\t\t\"desc\": \"Connects PHP to a Redis server, for cache, file locks and sessions. Entry added by Manager for Nextcloud.\"\n\t}";

/// The entry of 0.6.7, for undo.
const ENTRY_067: &str = "\t\"redis\": {\n\t\t\"enable_default\": false,\n\t\t\"desc\": \"Connects PHP to a Redis server, for cache, file locks and sessions. Entry added by Manager for Nextcloud.\"\n\t}";

/// The file inside the package folder.
pub const FILE: &str = "misc/extension_list.json";

/// The package of a PHP version, e.g. `PHP8.4`.
pub fn package(php_version: &str) -> String {
    format!("PHP{php_version}")
}

/// The module inside the package folder.
pub fn module(php_version: &str) -> String {
    format!("usr/local/lib/php{}/modules/redis.so", php_version.replace('.', ""))
}

/// Whether the list has `redis`; `None` when the text is no such list.
pub fn has_redis(text: &str) -> Option<bool> {
    match serde_json::from_str(text).ok()? {
        Value::Object(list) => Some(list.contains_key("redis")),
        _ => None,
    }
}

/// The list with `redis`. `None` when the text is no such list: a format
/// this version does not know is never changed.
pub fn with_redis(text: &str) -> Option<String> {
    let Value::Object(before) = serde_json::from_str(text).ok()? else { return None };
    if before.contains_key("redis") {
        return Some(text.to_string());
    }
    let (body, end) = text.rsplit_once('}')?;
    let body = body.trim_end();
    let comma = if before.is_empty() { "" } else { "," };
    let out = format!("{body}{comma}\n{ENTRY}\n}}{end}");
    // Everything else is as it was.
    let Value::Object(mut after) = serde_json::from_str(&out).ok()? else { return None };
    (after.remove("redis").is_some() && after == before).then_some(out)
}

/// The list without the manager's entry, for undo: the file may be a newer
/// one by now, so it is never replaced by the old text.
pub fn without_entry(text: &str) -> String {
    let out = [ENTRY, ENTRY_067].iter().fold(text.to_string(), |t, entry| t.replacen(&format!(",\n{entry}"), "", 1));
    if has_redis(&out) == Some(false) { out } else { text.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "{\n\t\"bcmath\": {\n\t\t\"enable_default\": true,\n\t\t\"desc\": \"Numbers {of} any size\"\n\t},\n\t\"openssl\": {\n\t\t\"desc\": \"Signatures\"\n\t}\n}\n";

    #[test]
    fn adds_one_entry_and_takes_it_back() {
        assert_eq!(has_redis(LIST), Some(false));
        let added = with_redis(LIST).unwrap();
        assert_eq!(has_redis(&added), Some(true));
        assert!(added.starts_with(LIST.trim_end().trim_end_matches('}').trim_end()), "{added}");
        let list: Value = serde_json::from_str(&added).unwrap();
        assert_eq!(list["redis"]["enable_default"], true);
        assert_eq!(without_entry(&added.replace(ENTRY, ENTRY_067)), LIST);
        assert_eq!(with_redis(&added).unwrap(), added);
        assert_eq!(without_entry(&added), LIST);
        // A list of a newer package without the entry stays as it is.
        assert_eq!(without_entry(LIST), LIST);
        // So does an entry somebody else wrote.
        let own = LIST.replace("bcmath", "redis");
        assert_eq!((with_redis(&own).unwrap(), without_entry(&own)), (own.clone(), own));
    }

    #[test]
    fn unknown_formats_are_left_alone() {
        for text in ["", "[]", "{", "{\"a\": 1} x", "null"] {
            assert_eq!(with_redis(text), None, "{text}");
            assert_eq!(without_entry(text), text);
        }
        assert_eq!(has_redis(&with_redis("{}").unwrap()), Some(true));
        assert_eq!((package("8.4"), module("8.4")), ("PHP8.4".into(), "usr/local/lib/php84/modules/redis.so".into()));
    }
}
