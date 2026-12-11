//! The log centre: errors from Nextcloud, Apache, nginx and PHP-FPM,
//! grouped, explained and masked.
//!
//! Every message is masked before it is shortened or grouped, so names,
//! addresses and paths never reach the summary.

use std::collections::HashMap;

use ncm_api::{LogGroup, LogSummary};

use crate::config::apache::harmless_message;
use crate::secrets::{mask_and_shorten, mask_line};

const SAMPLE: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Nextcloud,
    Apache,
    Nginx,
    PhpFpm,
}

impl Source {
    fn key(self) -> &'static str {
        match self {
            Self::Nextcloud => "nextcloud",
            Self::Apache => "apache",
            Self::Nginx => "nginx",
            Self::PhpFpm => "php-fpm",
        }
    }
}

/// One parsed line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    level: String,
    message: String,
    time: Option<u64>,
}

/// Known meanings of messages.
pub fn classify(source: Source, message: &str) -> (&'static str, bool) {
    let m = message;
    match source {
        Source::Nginx if m.contains("connect() to unix:") && m.contains("php-fpm") && m.contains("No such file") => {
            ("fpm-socket-missing", false)
        }
        Source::Nginx if m.contains("Connection reset by peer") && m.contains("upstream") => ("upstream-reset", false),
        Source::Nginx if m.contains("client intended to send too large body") => ("body-too-large", false),
        Source::Nginx if m.contains("upstream timed out") => ("upstream-timeout", false),
        Source::Nginx if (m.contains("open()") || m.contains("is not found")) && m.contains("No such file or directory") => {
            ("not-found", true)
        }
        Source::Apache if m.contains("AH00128") && (m.contains("favicon.ico") || m.contains("apple-touch-icon")) => {
            ("favicon-missing", true)
        }
        Source::Apache if harmless_message(m) => ("apache-info", true),
        Source::Apache if m.contains("open_basedir restriction") => ("open-basedir", false),
        Source::PhpFpm if m.contains("max_children setting") => ("fpm-max-children", false),
        Source::PhpFpm if m.contains("seems busy") => ("fpm-busy", false),
        Source::Nextcloud if m.contains("Could not find the session token") || m.contains("ExpiredTokenException") => {
            ("session-expired", true)
        }
        Source::Nextcloud if m.contains("Cannot modify header information") => ("headers-sent", false),
        Source::Nextcloud if m.contains("Login failed") || m.contains("Bruteforce attempt") => ("login-failed", false),
        Source::Nextcloud if m.contains("open_basedir") => ("open-basedir", false),
        Source::Nextcloud if m.contains("Memcache") || m.contains("Redis") => ("cache", false),
        Source::Nextcloud if m.contains("SQLSTATE") || m.contains("Doctrine") => ("database", false),
        _ => ("", false),
    }
}

/// Numbers, hex ids and quoted values vary between equal messages.
fn normalize(masked: &str) -> String {
    let re = regex::Regex::new(r"\b[0-9a-f]{8,}\b|\b\d+\b").expect("static regex");
    re.replace_all(masked, "#").into_owned()
}

fn parse_nextcloud(line: &str) -> Option<Entry> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let level = match v.get("level").and_then(serde_json::Value::as_u64) {
        Some(0) => "debug",
        Some(1) => "info",
        Some(2) => "warning",
        Some(3) => "error",
        Some(4) => "fatal",
        _ => "unknown",
    };
    let message = v.get("message").map(|m| m.as_str().map_or_else(|| m.to_string(), str::to_string)).unwrap_or_default();
    let exception = v.get("exception").and_then(|e| e.get("Exception")).and_then(|e| e.as_str()).unwrap_or_default();
    let message = if exception.is_empty() { message } else { format!("{exception}: {message}") };
    Some(Entry { level: level.into(), message, time: None })
}

fn parse_nginx(line: &str) -> Option<Entry> {
    // 2026/12/10 10:00:00 [error] 123#123: *45 message
    let open = line.find(" [")?;
    let close = line[open..].find("] ")? + open;
    let level = line[open + 2..close].to_string();
    let rest = &line[close + 2..];
    let message = rest.split_once(": ").map_or(rest, |(_, m)| m).trim_start_matches(|c: char| c == '*' || c.is_ascii_digit()).trim();
    Some(Entry { level, message: message.to_string(), time: None })
}

fn parse_apache(line: &str) -> Option<Entry> {
    // Web Station: uuid;date;client;level;"message"
    let parts: Vec<&str> = line.splitn(5, ';').collect();
    if parts.len() == 5 && parts[0].len() >= 32 {
        return Some(Entry { level: parts[3].trim().to_string(), message: parts[4].trim().trim_matches('"').to_string(), time: None });
    }
    // Classic: [date] [module:level] [pid ...] [client ...] message
    let mut rest = line;
    let mut level = String::new();
    let mut fields = 0;
    while rest.starts_with('[') {
        let end = rest.find(']')?;
        let field = &rest[1..end];
        if fields == 1 {
            level = field.rsplit(':').next().unwrap_or(field).to_string();
        }
        fields += 1;
        rest = rest[end + 1..].trim_start();
    }
    (fields > 0).then(|| Entry { level, message: rest.to_string(), time: None })
}

fn parse_fpm(line: &str) -> Option<Entry> {
    // [10-Dec-2026 10:00:00] WARNING: [pool x] message
    let end = line.find("] ")?;
    let rest = &line[end + 2..];
    let (level, message) = rest.split_once(": ")?;
    Some(Entry { level: level.to_ascii_lowercase(), message: message.to_string(), time: None })
}

/// Groups the lines of one log. Lines are masked first.
pub fn summarize(source: Source, lines: &[&str], into: &mut HashMap<(String, String, String), LogGroup>) {
    for line in lines {
        let entry = match source {
            Source::Nextcloud => parse_nextcloud(line),
            Source::Nginx => parse_nginx(line),
            Source::Apache => parse_apache(line),
            Source::PhpFpm => parse_fpm(line),
        };
        let Some(entry) = entry else { continue };
        if matches!(entry.level.as_str(), "debug" | "info" | "notice") && source == Source::Nextcloud {
            continue;
        }
        let (kind, harmless) = classify(source, &entry.message);
        let masked = mask_line(&entry.message);
        let key = (source.key().to_string(), kind.to_string(), if kind.is_empty() { normalize(&masked) } else { String::new() });
        let group = into.entry(key).or_insert_with(|| LogGroup {
            source: source.key().into(),
            kind: kind.into(),
            level: entry.level.clone(),
            sample: mask_and_shorten(&entry.message, SAMPLE),
            count: 0,
            last: entry.time,
            harmless,
        });
        group.count += 1;
        if entry.time.is_some() {
            group.last = entry.time;
        }
    }
}

/// The groups, most frequent first, at most `limit`.
pub fn finish(groups: HashMap<(String, String, String), LogGroup>, limit: usize) -> LogSummary {
    let mut list: Vec<LogGroup> = groups.into_values().collect();
    list.sort_by(|a, b| b.count.cmp(&a.count).then(a.sample.cmp(&b.sample)));
    list.truncate(limit);
    LogSummary { groups: list }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_masks() {
        let mut g = HashMap::new();
        let nginx = [
            "2026/12/10 10:00:00 [error] 123#123: *45 connect() to unix:/run/php-fpm/php-abc.sock failed (2: No such file or directory) while connecting to upstream, client: 203.0.113.9, server: cloud.example.com",
            "2026/12/10 10:00:05 [error] 123#123: *46 connect() to unix:/run/php-fpm/php-abc.sock failed (2: No such file or directory) while connecting to upstream, client: 198.51.100.2, server: cloud.example.com",
        ];
        summarize(Source::Nginx, &nginx, &mut g);
        let apache = [
            "d7ba399c-49f8-4383-b3d4-8ae8e7dceac9;Thu Dec 10 10:00:00 2026;203.0.113.9;info;\"AH00128: File does not exist: /volume1/web/nextcloud/favicon.ico\"",
        ];
        summarize(Source::Apache, &apache, &mut g);
        let nc =
            [r#"{"level":3,"message":"Login failed: 'alice' (Remote IP: 203.0.113.9)","user":"alice"}"#, r#"{"level":1,"message":"info"}"#];
        summarize(Source::Nextcloud, &nc, &mut g);
        let s = finish(g, 10);
        let text = serde_json::to_string(&s).unwrap();
        assert!(!text.contains("203.0.113.9"), "{text}");
        assert!(!text.contains("alice"), "{text}");
        assert!(!text.contains("cloud.example.com"), "{text}");
        let fpm = s.groups.iter().find(|x| x.kind == "fpm-socket-missing").unwrap();
        assert_eq!(fpm.count, 2);
        assert!(s.groups.iter().any(|x| x.kind == "favicon-missing" && x.harmless));
        assert!(s.groups.iter().any(|x| x.kind == "login-failed"));
        assert_eq!(s.groups.len(), 3);
    }

    #[test]
    fn classic_apache_and_fpm() {
        let e = parse_apache("[Thu Dec 10 10:00:00.1 2026] [core:info] [pid 1:tid 2] [client 203.0.113.9:1] AH00128: File does not exist")
            .unwrap();
        assert_eq!(e.level, "info");
        assert!(e.message.starts_with("AH00128"));
        let f =
            parse_fpm("[10-Dec-2026 10:00:00] WARNING: [pool www] server reached max_children setting (20), consider raising it").unwrap();
        assert_eq!(f.level, "warning");
        assert_eq!(classify(Source::PhpFpm, &f.message).0, "fpm-max-children");
    }
}
