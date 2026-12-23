//! The log centre: errors from Nextcloud, Apache, nginx and PHP-FPM,
//! grouped, explained and masked.
//!
//! Every message is masked before it is shortened or grouped, so names,
//! addresses and paths never reach the summary.

use std::collections::{BTreeMap, HashMap};

use ncm_api::{LogGroup, LogSummary};

use crate::config::apache::harmless_message;
use crate::secrets::{mask_and_shorten, mask_line};

const SAMPLE: usize = 280;
const DAY: u64 = 86_400;
/// After this many days without a new entry a message is old.
const OLD_DAYS: u64 = 7;

/// How the lines are read.
#[derive(Debug, Default)]
pub struct Reading {
    /// Seconds the NAS's clock is ahead of UTC: these logs have local times.
    pub offset: i64,
    pub now: u64,
    /// Messages marked as done, with the time: only later entries count.
    pub seen: BTreeMap<String, u64>,
    /// Addresses of the installation.
    pub hosts: Vec<String>,
}

/// Seconds since 1970 of a date and time, as if it were UTC.
fn civil(y: i64, m: i64, d: i64, time: &str) -> Option<i64> {
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let mut t = time.split(['.', '+', 'Z']).next()?.split(':').map(str::parse::<i64>);
    let (h, min, s) = (t.next()?.ok()?, t.next()?.ok()?, t.next()?.ok()?);
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2 / 400;
    let yoe = y2 - era * 400;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m2 + 2) / 5 + d - 1 - 719_468;
    Some(days * 86_400 + h * 3600 + min * 60 + s)
}

fn month(name: &str) -> Option<i64> {
    let names = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    names.iter().position(|n| *n == name).and_then(|i| i64::try_from(i + 1).ok())
}

/// `2026/12/10 10:00:00` or `2026-12-10T10:00:00`.
fn numeric_time(text: &str) -> Option<i64> {
    let (date, time) = text.trim().split_once([' ', 'T'])?;
    let mut d = date.split(['/', '-']).map(str::parse::<i64>);
    civil(d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?, time)
}

/// `Thu Dec 10 10:00:00.123 2026`.
fn apache_time(text: &str) -> Option<i64> {
    let f: Vec<&str> = text.split_whitespace().collect();
    if f.len() != 5 {
        return None;
    }
    civil(f[4].parse().ok()?, month(f[1])?, f[2].parse().ok()?, f[3])
}

/// `10-Dec-2026 10:00:00`.
fn fpm_time(text: &str) -> Option<i64> {
    let (date, time) = text.split_once(' ')?;
    let d: Vec<&str> = date.split('-').collect();
    if d.len() != 3 {
        return None;
    }
    civil(d[2].parse().ok()?, month(d[1])?, d[0].parse().ok()?, time.split(' ').next()?)
}

/// Nextcloud writes ISO 8601 with the zone: seconds in UTC.
fn iso_time(text: &str) -> Option<i64> {
    let local = numeric_time(text)?;
    let zone = text.get(19..).unwrap_or_default();
    let zone = zone.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let sign = match zone.chars().next() {
        None | Some('Z') => return Some(local),
        Some('+') => 1,
        Some('-') => -1,
        _ => return None,
    };
    let (h, m) = zone[1..].split_once(':')?;
    Some(local - sign * (h.parse::<i64>().ok()? * 3600 + m.parse::<i64>().ok()? * 60))
}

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
pub(crate) struct Entry {
    pub(crate) level: String,
    pub(crate) message: String,
    /// Seconds since 1970; local time except for Nextcloud.
    pub(crate) time: Option<i64>,
}

/// Known meanings of messages.
pub fn classify(source: Source, message: &str) -> (&'static str, bool) {
    let m = message;
    match source {
        Source::Nginx if m.contains("connect() to unix:") && m.contains("php-fpm") && m.contains("No such file") => {
            ("fpm-socket-missing", false)
        }
        Source::Nginx if (m.contains("Connection reset by peer") || m.contains("prematurely closed")) && m.contains("upstream") => {
            ("upstream-reset", false)
        }
        Source::Nginx if m.contains("client intended to send too large body") => ("body-too-large", false),
        Source::Nginx if m.contains("upstream timed out") => ("upstream-timeout", false),
        Source::Nginx if m.contains("Connection refused") && m.contains("upstream") => ("upstream-refused", false),
        Source::Nginx if m.contains("no live upstreams") => ("upstream-refused", false),
        Source::Nginx if m.contains("upstream sent too big header") => ("header-too-big", false),
        // Strangers trying addresses and old encryption: turned away.
        Source::Nginx if m.contains("SSL_do_handshake() failed") || m.contains("SSL_read() failed") => ("ssl-handshake", true),
        Source::Nginx if m.contains("access forbidden by rule") || m.contains("directory index of") => ("forbidden", true),
        Source::Apache if m.contains("AH01630") => ("forbidden", true),
        Source::Nginx
            if (m.contains("open()") || m.contains("stat()") || m.contains("is not found")) && m.contains("No such file or directory") =>
        {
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
    let time = v.get("time").and_then(|t| t.as_str()).and_then(iso_time);
    Some(Entry { level: level.into(), message, time })
}

fn parse_nginx(line: &str) -> Option<Entry> {
    // 2026/12/10 10:00:00 [error] 123#123: *45 message
    let open = line.find(" [")?;
    let close = line[open..].find("] ")? + open;
    let level = line[open + 2..close].to_string();
    let rest = &line[close + 2..];
    let message = rest.split_once(": ").map_or(rest, |(_, m)| m).trim_start_matches(|c: char| c == '*' || c.is_ascii_digit()).trim();
    Some(Entry { level, message: message.to_string(), time: numeric_time(&line[..open]) })
}

fn parse_apache(line: &str) -> Option<Entry> {
    // Web Station: uuid;date;client;level;"message"
    let parts: Vec<&str> = line.splitn(5, ';').collect();
    if parts.len() == 5 && parts[0].len() >= 32 {
        return Some(Entry {
            level: parts[3].trim().to_string(),
            message: parts[4].trim().trim_matches('"').to_string(),
            time: apache_time(parts[1]),
        });
    }
    // Classic: [date] [module:level] [pid ...] [client ...] message
    let mut rest = line;
    let mut level = String::new();
    let mut fields = 0;
    let mut time = None;
    while rest.starts_with('[') {
        let end = rest.find(']')?;
        let field = &rest[1..end];
        if fields == 0 {
            time = apache_time(field);
        }
        if fields == 1 {
            level = field.rsplit(':').next().unwrap_or(field).to_string();
        }
        fields += 1;
        rest = rest[end + 1..].trim_start();
    }
    (fields > 0).then(|| Entry { level, message: rest.to_string(), time })
}

fn parse_fpm(line: &str) -> Option<Entry> {
    // [10-Dec-2026 10:00:00] WARNING: [pool x] message
    let end = line.find("] ")?;
    let rest = &line[end + 2..];
    let (level, message) = rest.split_once(": ")?;
    Some(Entry { level: level.to_ascii_lowercase(), message: message.to_string(), time: fpm_time(line[..end].trim_start_matches('[')) })
}

pub(crate) fn parse(source: Source, line: &str) -> Option<Entry> {
    match source {
        Source::Nextcloud => parse_nextcloud(line),
        Source::Nginx => parse_nginx(line),
        Source::Apache => parse_apache(line),
        Source::PhpFpm => parse_fpm(line),
    }
}

/// The website an nginx line is about.
fn site(message: &str, hosts: &[String]) -> &'static str {
    let part = |from: &str, to: &[char]| {
        message.split_once(from).and_then(|(_, r)| r.split(to).next()).map(|h| h.split(':').next().unwrap_or(h).trim().to_ascii_lowercase())
    };
    let host = part("host: \"", &['"']).filter(|h| !h.is_empty() && h != "localhost");
    let server = part("server: ", &[',']).filter(|h| !h.is_empty() && h != "_");
    match host.or(server) {
        Some(h) if hosts.iter().any(|x| x.eq_ignore_ascii_case(&h)) => "own",
        Some(h) if !hosts.is_empty() && !h.starts_with(|c: char| c.is_ascii_digit()) => "other",
        _ => "",
    }
}

fn key_of(parts: [&str; 4]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(&Sha256::digest(parts.join("\n").as_bytes())[..8])
}

/// Groups the lines of one log. Lines are masked first.
pub fn summarize(source: Source, lines: &[&str], how: &Reading, into: &mut HashMap<String, LogGroup>) {
    for line in lines {
        let Some(entry) = parse(source, line) else { continue };
        if matches!(entry.level.as_str(), "debug" | "info" | "notice") && source == Source::Nextcloud {
            continue;
        }
        let (kind, harmless) = classify(source, &entry.message);
        let site = if source == Source::Nginx { site(&entry.message, &how.hosts) } else { "" };
        // Who asked and for what differs between equal errors.
        let what = if source == Source::Nginx { entry.message.split(", client: ").next().unwrap_or_default() } else { &entry.message };
        let text = if kind.is_empty() { normalize(&mask_line(what)) } else { String::new() };
        let key = key_of([source.key(), kind, &text, site]);
        let shift = if source == Source::Nextcloud { 0 } else { how.offset };
        let time = entry.time.and_then(|t| u64::try_from(t - shift).ok());
        if how.seen.get(&key).is_some_and(|seen| time.is_none_or(|t| t <= *seen)) {
            continue;
        }
        let group = into.entry(key.clone()).or_insert_with(|| LogGroup {
            source: source.key().into(),
            kind: kind.into(),
            level: entry.level.clone(),
            sample: String::new(),
            count: 0,
            first: time,
            last: time,
            day: 0,
            harmless,
            key,
            site: site.into(),
            old: false,
        });
        group.count += 1;
        // The newest message is the one to show.
        if group.sample.is_empty() || time >= group.last {
            group.sample = mask_and_shorten(&entry.message, SAMPLE);
        }
        group.first = [group.first, time].into_iter().flatten().min();
        group.last = group.last.max(time);
        if time.is_some_and(|t| t + DAY > how.now) {
            group.day += 1;
        }
        group.old = group.last.is_some_and(|t| t + OLD_DAYS * DAY < how.now);
    }
}

/// The groups, most frequent first, at most `limit`.
pub fn finish(groups: HashMap<String, LogGroup>, limit: usize) -> LogSummary {
    let mut list: Vec<LogGroup> = groups.into_values().collect();
    list.sort_by(|a, b| b.count.cmp(&a.count).then(a.sample.cmp(&b.sample)));
    list.truncate(limit);
    LogSummary { groups: list, hidden: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_masks() {
        let mut g = HashMap::new();
        let how = Reading::default();
        let nginx = [
            "2026/12/10 10:00:00 [error] 123#123: *45 connect() to unix:/run/php-fpm/php-abc.sock failed (2: No such file or directory) while connecting to upstream, client: 203.0.113.9, server: cloud.example.com",
            "2026/12/10 10:00:05 [error] 123#123: *46 connect() to unix:/run/php-fpm/php-abc.sock failed (2: No such file or directory) while connecting to upstream, client: 198.51.100.2, server: cloud.example.com",
        ];
        summarize(Source::Nginx, &nginx, &how, &mut g);
        let apache = [
            "123e4567-e89b-42d3-a456-426614174001;Thu Dec 10 10:00:00 2026;203.0.113.9;info;\"AH00128: File does not exist: /volume1/web/nextcloud/favicon.ico\"",
        ];
        summarize(Source::Apache, &apache, &how, &mut g);
        let nc =
            [r#"{"level":3,"message":"Login failed: 'alice' (Remote IP: 203.0.113.9)","user":"alice"}"#, r#"{"level":1,"message":"info"}"#];
        summarize(Source::Nextcloud, &nc, &how, &mut g);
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
    fn times_sites_and_marks() {
        let utc = 1_796_896_800; // 2026-12-10 10:00:00
        assert_eq!(numeric_time("2026/12/10 10:00:00"), Some(utc));
        assert_eq!(apache_time("Thu Dec 10 10:00:00.123 2026"), Some(utc));
        assert_eq!(fpm_time("10-Dec-2026 10:00:00"), Some(utc));
        assert_eq!(iso_time("2026-12-10T11:00:00+01:00"), Some(utc));
        assert_eq!(iso_time("2026-12-10T10:00:00+00:00"), Some(utc));
        assert_eq!(numeric_time("2028/02/29 00:00:00"), Some(1_835_395_200));
        assert_eq!(numeric_time("yesterday"), None);

        let line = |time: &str, host: &str, path: &str| {
            format!(
                "2026/12/{time} [error] 1#1: *4 something odd, client: 203.0.113.9, server: {host}, request: \"GET {path} HTTP/1.1\", host: \"{host}\""
            )
        };
        let text = [
            line("01 10:00:00", "cloud.example.com", "/a"),
            line("10 10:00:00", "cloud.example.com", "/b"),
            line("10 11:00:00", "photos.example.com", "/a"),
        ];
        let lines: Vec<&str> = text.iter().map(String::as_str).collect();
        // One hour ahead of UTC, looked at an hour after the last entry.
        let utc = u64::try_from(utc).unwrap();
        let mut how = Reading { offset: 3600, now: utc + 3600, hosts: vec!["cloud.example.com".into()], ..Reading::default() };
        let read = |how: &Reading| {
            let mut g = HashMap::new();
            summarize(Source::Nginx, &lines, how, &mut g);
            finish(g, 9).groups
        };
        let groups = read(&how);
        assert_eq!(groups.len(), 2, "{groups:?}");
        let own = &groups[0];
        assert_eq!((own.count, own.day, own.site.as_str(), own.last), (2, 1, "own", Some(utc - 3600)));
        assert!(own.first < own.last && !own.old && own.sample.contains("GET /b"), "{own:?}");
        assert_eq!(groups[1].site, "other");
        // Marked as done after the first entry: only the later one is left.
        how.seen.insert(own.key.clone(), utc - 5 * DAY);
        assert_eq!(read(&how)[0].count, 1);
        how.seen.insert(own.key.clone(), utc);
        assert!(read(&how).iter().all(|g| g.site == "other"));
        how.now = utc + 8 * DAY;
        assert!(read(&how)[0].old);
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
