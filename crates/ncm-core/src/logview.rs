//! Reading a log line by line for the log viewer.
//!
//! Without `names` every text is masked like in the log centre; with it the
//! user sees the lines as they are (the agent asks for the password first).

use ncm_api::{LogDetail, LogLine};
use serde_json::Value;

use crate::logs::{Entry, Source, parse};
use crate::secrets::{mask_and_shorten, mask_line, shorten};

/// Entries of one page.
pub const PAGE: usize = 100;
const MESSAGE: usize = 6000;
const TRACE: usize = 30;

/// What the viewer shows.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Lowest level: 0 debug, 1 info, 2 warning, 3 error, 4 fatal.
    pub level: u8,
    /// Lower case; empty for everything.
    pub search: String,
    pub names: bool,
    /// Seconds the clock of the NAS is ahead of UTC.
    pub offset: i64,
}

/// Ids of the logs the viewer opens: `nextcloud`, the web logs, or
/// `copy:<file name>` for a file next to Nextcloud's log.
pub fn valid_file(id: &str) -> bool {
    matches!(id, "nextcloud" | "nginx" | "apache" | "php-fpm") || id.strip_prefix("copy:").is_some_and(valid_copy)
}

/// A plain file name: no folder, not hidden.
pub fn valid_copy(name: &str) -> bool {
    (1..=120).contains(&name.len())
        && !name.starts_with(['.', '-'])
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Whether `name` is a copy of the log `log` in the same folder:
/// `nextcloud.log.1`, `nextcloud.log-1766000000.gz`, `nextcloud.log.old`.
pub fn is_copy(log: &str, name: &str) -> bool {
    valid_copy(name) && name.strip_prefix(log).is_some_and(|rest| rest.len() > 1 && rest.starts_with(['.', '-']))
}

fn rank(level: &str) -> u8 {
    match level {
        "debug" | "trace" => 0,
        "info" | "notice" | "unknown" => 1,
        "warn" | "warning" => 2,
        "error" => 3,
        "crit" | "critical" | "alert" | "emerg" | "fatal" => 4,
        _ => 1,
    }
}

fn level_name(level: &str) -> &'static str {
    ["debug", "info", "warning", "error", "fatal"][usize::from(rank(level))]
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    // Nextcloud writes `--` for "nobody" and "no address".
    v.get(key).and_then(Value::as_str).filter(|s| *s != "--").unwrap_or_default()
}

/// Whether a line passes the filter. Cheap: nothing is masked here.
pub fn matches(source: Source, line: &str, f: &Filter) -> bool {
    let Some(entry) = parse(source, line) else {
        return f.level == 0 && !line.trim().is_empty() && line.to_lowercase().contains(&f.search);
    };
    if rank(&entry.level) < f.level {
        return false;
    }
    if f.search.is_empty() || entry.message.to_lowercase().contains(&f.search) {
        return true;
    }
    source == Source::Nextcloud
        && serde_json::from_str::<Value>(line)
            .is_ok_and(|v| ["app", "user", "url", "remoteAddr", "reqId"].iter().any(|k| text(&v, k).to_lowercase().contains(&f.search)))
}

/// The part of a program path below the webroot.
fn below_webroot(path: &str) -> &str {
    let at = ["/lib/", "/apps/", "/custom_apps/", "/core/", "/3rdparty/", "/ocs/", "/remote.php", "/index.php", "/cron.php"]
        .iter()
        .filter_map(|m| path.find(m))
        .min();
    at.map_or(path, |i| &path[i + 1..])
}

/// An address without what names people or files.
fn mask_url(url: &str) -> String {
    let path = url.split('?').next().unwrap_or_default();
    let parts: Vec<&str> = path.split('/').collect();
    let short = if parts.len() > 4 { format!("{}/…", parts[..4].join("/")) } else { path.to_string() };
    mask_line(&short)
}

fn place(v: &Value) -> String {
    let file = v.get("File").or_else(|| v.get("file")).and_then(Value::as_str).unwrap_or_default();
    let line = v.get("Line").or_else(|| v.get("line")).and_then(Value::as_u64);
    match (file.is_empty(), line) {
        (true, _) => String::new(),
        (_, Some(l)) => format!("{}:{l}", below_webroot(file)),
        _ => below_webroot(file).to_string(),
    }
}

fn trace(e: &Value) -> String {
    let calls = e.get("Trace").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    // Only places and names of functions, never their arguments.
    let lines: Vec<String> = calls
        .iter()
        .take(TRACE)
        .map(|c| {
            let name = [text(c, "class"), text(c, "type"), text(c, "function")].concat();
            format!("{} {name}", place(c)).trim().to_string()
        })
        .collect();
    lines.join("\n")
}

/// A line as the viewer shows it.
pub fn render(source: Source, line: &str, f: &Filter) -> LogLine {
    let show = |s: &str, max: usize| if f.names { shorten(s, max) } else { mask_and_shorten(s, max) };
    let Some(Entry { level, message, time }) = parse(source, line) else {
        return LogLine { time: None, level: String::new(), app: String::new(), message: show(line, MESSAGE), details: Vec::new() };
    };
    let shift = if source == Source::Nextcloud { 0 } else { f.offset };
    let mut out = LogLine {
        time: time.and_then(|t| u64::try_from(t - shift).ok()),
        level: level_name(&level).into(),
        app: String::new(),
        message: show(&message, MESSAGE),
        details: Vec::new(),
    };
    if source != Source::Nextcloud {
        return out;
    }
    let v: Value = serde_json::from_str(line).unwrap_or_default();
    // What Nextcloud writes when no app was running.
    out.app = show(text(&v, "app"), 80).replace("no app in context", "");
    let mut add = |name: &str, value: String| {
        if !value.is_empty() {
            out.details.push(LogDetail { name: name.into(), value });
        }
    };
    let hidden = |s: &str, instead: &str| if s.is_empty() || f.names { s.to_string() } else { instead.to_string() };
    add("user", hidden(text(&v, "user"), "<user>"));
    add("address", hidden(text(&v, "remoteAddr"), "<ip>"));
    let url = text(&v, "url");
    let url = if f.names { shorten(url, 600) } else { mask_url(url) };
    add("request", if url.is_empty() { url } else { format!("{} {url}", text(&v, "method")).trim().to_string() });
    add("agent", show(text(&v, "userAgent"), 300));
    if let Some(e) = v.get("exception").filter(|e| e.is_object()) {
        add("place", show(&place(e), 300));
        let calls = trace(e);
        add("trace", if f.names { calls } else { calls.lines().map(mask_line).collect::<Vec<_>>().join("\n") });
    }
    add("version", text(&v, "version").to_string());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = r#"{"reqId":"abc","level":3,"time":"2026-12-10T10:00:00+01:00","remoteAddr":"203.0.113.9","user":"alice","app":"files","method":"PUT","url":"/remote.php/dav/files/alice/Taxes/2026.pdf?x=1","message":"No space for alice@example.com","userAgent":"Mozilla/5.0","version":"35.0.4","exception":{"Exception":"OCP\\Files\\NotEnoughSpaceException","Message":"m","Code":0,"File":"/volume1/web/nextcloud/lib/private/Files/View.php","Line":12,"Trace":[{"file":"/volume1/web/nextcloud/apps/dav/lib/File.php","line":7,"function":"put","class":"OCA\\DAV\\File","type":"->","args":["geheim"]}]}}"#;

    #[test]
    fn a_line_is_readable_and_masked() {
        let l = render(Source::Nextcloud, LINE, &Filter::default());
        assert_eq!((l.time, l.level.as_str(), l.app.as_str()), (Some(1_796_893_200), "error", "files"));
        let all = serde_json::to_string(&l).unwrap();
        for private in ["alice", "203.0.113.9", "Taxes", "2026.pdf", "geheim", "/volume1"] {
            assert!(!all.contains(private), "{private}: {all}");
        }
        let detail = |n: &str| l.details.iter().find(|d| d.name == n).map(|d| d.value.as_str());
        assert_eq!(detail("place"), Some("lib/private/Files/View.php:12"));
        assert_eq!(detail("trace"), Some(r"apps/dav/lib/File.php:7 OCA\DAV\File->put"));
        assert_eq!(detail("request"), Some("PUT /remote.php/dav/files/…"));

        let l = render(Source::Nextcloud, LINE, &Filter { names: true, ..Filter::default() });
        let all = serde_json::to_string(&l).unwrap();
        assert!(all.contains("alice@example.com") && all.contains("203.0.113.9") && all.contains("2026.pdf"));
        assert!(!all.contains("geheim"), "arguments of functions are never shown");
    }

    #[test]
    fn filters_by_level_and_text() {
        let hit = |level, search: &str| matches(Source::Nextcloud, LINE, &Filter { level, search: search.into(), ..Filter::default() });
        assert!(hit(0, "") && hit(3, "no space") && hit(0, "files") && hit(0, "alice"));
        assert!(!hit(4, "") && !hit(0, "calendar"));
        // What is no entry is still shown, but only without a level.
        let f = Filter::default();
        assert!(matches(Source::Nextcloud, "PHP Fatal error", &f) && !matches(Source::Nextcloud, "  ", &f));
        assert!(!matches(Source::Nextcloud, "PHP Fatal error", &Filter { level: 2, ..f }));
    }

    #[test]
    fn names_of_files() {
        for good in ["nextcloud", "nginx", "copy:nextcloud.log.1", "copy:nextcloud.log-1766000000.gz"] {
            assert!(valid_file(good), "{good}");
        }
        for bad in ["", "copy:", "copy:../x", "copy:a/b", "copy:.htaccess", "copy:-rf", "/etc/passwd", "copy:a\0"] {
            assert!(!valid_file(bad), "{bad}");
        }
        assert!(is_copy("nextcloud.log", "nextcloud.log.1") && is_copy("nextcloud.log", "nextcloud.log-1.gz"));
        assert!(
            !is_copy("nextcloud.log", "nextcloud.log") && !is_copy("nextcloud.log", "nextcloud.logx") && !is_copy("nextcloud.log", "x")
        );
    }
}
