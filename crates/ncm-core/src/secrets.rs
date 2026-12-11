//! Secrets and personal data: recognise them, mask them, never pass them on.
//!
//! Rule for every text that leaves the NAS or goes into a log summary: mask
//! first, shorten afterwards, and never cut inside a token. A shortened host
//! name would no longer match its own mask.

use std::sync::OnceLock;

use regex::Regex;

/// Config keys whose values are secret (Nextcloud marks them sensitive too).
pub fn is_secret_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    ["password", "passwd", "secret", "salt", "token", "instanceid", "privatekey", "private_key", "apikey", "api_key"]
        .iter()
        .any(|s| k.contains(s))
        || k == "mail_smtpname"
}

struct Patterns {
    email: Regex,
    url_host: Regex,
    ipv4: Regex,
    ipv6: Regex,
    hostname: Regex,
    user: Regex,
    long_token: Regex,
    quoted_login: Regex,
    volume_path: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        email: Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").expect("regex"),
        url_host: Regex::new(r"(?i)\b(https?|wss?|ftp)://[^\s/:'\x22<>]+").expect("regex"),
        ipv4: Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b").expect("regex"),
        ipv6: Regex::new(r"(?i)\b(?:[0-9a-f]{1,4}:){2,7}[0-9a-f]{0,4}\b|::(?:[0-9a-f]{1,4}:?){1,7}").expect("regex"),
        hostname: Regex::new(r"(?i)\b(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+(?:[a-z]{2,24})\b").expect("regex"),
        user: Regex::new(r#"(?i)\b(user(?:name)?|login|uid|account)(["']?\s*[:=]\s*["']?|\s+["'])([^\s"',;\]\)]+)"#).expect("regex"),
        quoted_login: Regex::new(r"(?i)(login failed:?\s*|user\s+|for\s+)['\x22][^'\x22]{1,128}['\x22]").expect("regex"),
        long_token: Regex::new(r"\b[A-Za-z0-9+_-]{32,}={0,2}").expect("regex"),
        volume_path: Regex::new(r"/(volume[0-9]+)(/[^\s'\x22:;,)\]]*)?").expect("regex"),
    })
}

/// File names Nextcloud and PHP use, kept readable in masked text.
const SAFE_NAMES: &[&str] = &[
    "index.php",
    "remote.php",
    "public.php",
    "status.php",
    "cron.php",
    "config.php",
    "favicon.ico",
    "apple-touch-icon.png",
    "robots.txt",
    "nextcloud.log",
    "php-fpm.sock",
    "user.conf",
    "occ.php",
    "console.php",
    "version.php",
    "update.php",
    "ocs-provider",
    "ocm-provider",
];

/// Masks addresses, names, tokens and paths in one line. The result keeps
/// the structure (`<ip>`, `<host>`, `<email>`, `<user>`, `<token>`,
/// `/volumeN/<path>`) so equal messages group together.
pub fn mask_line(line: &str) -> String {
    let p = patterns();
    let s = p.quoted_login.replace_all(line, "${1}'<user>'");
    let s = p.email.replace_all(&s, "<email>");
    let s = p.url_host.replace_all(&s, "$1://<host>");
    let s = p.user.replace_all(&s, "$1$2<user>");
    let s = p.ipv4.replace_all(&s, "<ip>");
    let s = p.ipv6.replace_all(&s, |c: &regex::Captures<'_>| {
        // Times like 12:30:45 look like IPv6; keep them.
        let m = &c[0];
        if m.split(':').all(|g| g.len() <= 2 && g.chars().all(|ch| ch.is_ascii_digit())) { m.to_string() } else { "<ip>".to_string() }
    });
    let s = p.volume_path.replace_all(&s, |c: &regex::Captures<'_>| {
        if c.get(2).is_some_and(|m| m.as_str().len() > 1) { format!("/{}/<path>", &c[1]) } else { format!("/{}", &c[1]) }
    });
    let s = p.hostname.replace_all(&s, |c: &regex::Captures<'_>| {
        let m = &c[0];
        if SAFE_NAMES.iter().any(|n| n.eq_ignore_ascii_case(m)) || looks_like_file(m) || looks_like_code(m) || !public_suffix(m) {
            m.to_string()
        } else {
            "<host>".to_string()
        }
    });
    let s = p.long_token.replace_all(&s, |c: &regex::Captures<'_>| {
        // Tokens mix letters and digits; long snake_case names do not.
        let m = &c[0];
        if m.chars().any(|ch| ch.is_ascii_digit()) && m.chars().any(|ch| ch.is_ascii_alphabetic()) {
            "<token>".to_string()
        } else {
            m.to_string()
        }
    });
    s.into_owned()
}

/// Shortens masked text to at most `max` characters without cutting inside
/// a word or placeholder.
pub fn shorten(masked: &str, max: usize) -> String {
    if masked.chars().count() <= max {
        return masked.to_string();
    }
    let mut out = String::new();
    for word in masked.split_inclusive(char::is_whitespace) {
        if out.chars().count() + word.chars().count() > max {
            break;
        }
        out.push_str(word);
    }
    let mut out = out.trim_end().to_string();
    out.push('…');
    out
}

/// Mask, then keep the end (where errors are) of at most `max` characters,
/// starting at a line.
pub fn mask_and_tail(text: &str, max: usize) -> String {
    let masked: Vec<String> = text.lines().map(mask_line).collect();
    let mut out: Vec<&str> = Vec::new();
    let mut len = 0;
    for line in masked.iter().rev() {
        if len + line.len() + 1 > max {
            break;
        }
        len += line.len() + 1;
        out.push(line);
    }
    out.reverse();
    out.join("\n")
}

/// Mask, then shorten: the only safe order.
pub fn mask_and_shorten(line: &str, max: usize) -> String {
    shorten(&mask_line(line), max)
}

/// Whether the last label is a real top-level domain (so `overwrite.cli.url`
/// or `net.core.somaxconn` are not taken for host names). Two-letter country
/// codes count, except a few that are common file extensions.
fn public_suffix(name: &str) -> bool {
    const GENERIC: &[&str] = &[
        "com",
        "net",
        "org",
        "info",
        "biz",
        "io",
        "app",
        "dev",
        "cloud",
        "online",
        "site",
        "xyz",
        "eu",
        "name",
        "pro",
        "mobi",
        "tech",
        "page",
        "space",
        "website",
        "store",
        "shop",
        "blog",
        "home",
        "lan",
        "local",
        "internal",
        "arpa",
        "example",
        "invalid",
        "test",
        "localhost",
        "box",
        "network",
        "systems",
        "services",
        "email",
        "host",
        "server",
    ];
    const NOT_COUNTRY: &[&str] = &["js", "md", "sh", "py", "rb", "so", "ts", "cs", "gz", "xz", "db", "id", "ok", "rs"];
    let tld = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    GENERIC.contains(&tld.as_str())
        || (tld.len() == 2 && tld.chars().all(|c| c.is_ascii_lowercase()) && !NOT_COUNTRY.contains(&tld.as_str()))
}

fn looks_like_file(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("");
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "php"
            | "js"
            | "css"
            | "png"
            | "jpg"
            | "svg"
            | "ico"
            | "json"
            | "log"
            | "conf"
            | "ini"
            | "sock"
            | "txt"
            | "html"
            | "xml"
            | "md"
            | "so"
            | "mjs"
    )
}

fn looks_like_code(name: &str) -> bool {
    // PHP classes and methods like OC\Files\Cache.php or Sabre.DAV are no hosts.
    let first = name.split('.').next().unwrap_or("");
    first.chars().next().is_some_and(char::is_uppercase)
}

/// Every value that must not appear in a report; used for the final check.
#[derive(Debug, Default)]
pub struct Canaries {
    values: Vec<String>,
}

impl Canaries {
    pub fn add(&mut self, value: &str) {
        let v = value.trim();
        // Short values would match by chance (`on`, `1`).
        if v.chars().count() >= 4 && !self.values.iter().any(|x| x == v) {
            self.values.push(v.to_string());
        }
    }

    /// The canaries that occur in `text` (case-insensitive), by index.
    pub fn found_in(&self, text: &str) -> Vec<usize> {
        let lower = text.to_lowercase();
        self.values.iter().enumerate().filter(|(_, v)| lower.contains(&v.to_lowercase())).map(|(i, _)| i).collect()
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_people_and_places() {
        let line = r#"Login failed: 'alice' (Remote IP: 203.0.113.7) for user "alice" at https://cloud.example.com/index.php mail bob@example.org /volume1/homes/alice/x.txt"#;
        let m = mask_line(line);
        assert!(!m.contains("203.0.113.7"), "{m}");
        assert!(!m.contains("cloud.example.com"), "{m}");
        assert!(!m.contains("bob@example.org"), "{m}");
        assert!(!m.contains("homes/alice"), "{m}");
        assert!(m.contains("<ip>"));
        assert!(m.contains("/volume1/<path>"));
    }

    #[test]
    fn keeps_times_and_files() {
        let m = mask_line("12:30:45 GET /index.php/apps/files 404 favicon.ico OC.Files.Cache");
        assert!(m.contains("12:30:45"), "{m}");
        assert!(m.contains("favicon.ico"));
        assert!(m.contains("index.php"));
    }

    #[test]
    fn masks_before_shortening() {
        // A long host name cut in half would escape the mask.
        let host = format!("{}.example.net", "a".repeat(40));
        let line = format!("upstream timed out to {host} while reading");
        let short = mask_and_shorten(&line, 30);
        assert!(!short.contains("aaaa"), "{short}");
    }

    #[test]
    fn shortens_at_word_edges() {
        let s = shorten("one two three four five", 10);
        assert_eq!(s, "one two…");
    }

    #[test]
    fn config_keys_are_no_hosts() {
        let m = mask_line(
            "System config value overwrite.cli.url set to string https://cloud.example.com; net.core.somaxconn = 65535; shareapi_allow_share_dialog_user_enumeration",
        );
        assert!(m.contains("overwrite.cli.url"), "{m}");
        assert!(m.contains("net.core.somaxconn"), "{m}");
        assert!(m.contains("shareapi_allow_share_dialog_user_enumeration"), "{m}");
        assert!(!m.contains("cloud.example.com"), "{m}");
        let host = mask_line("connect to nas.fritz.box and cloud.example.de");
        assert!(!host.contains("fritz.box") && !host.contains("example.de"), "{host}");
    }

    #[test]
    fn tokens_are_masked() {
        let m = mask_line("token=abcdefghijklmnopqrstuvwxyz0123456789ABCD");
        assert!(m.contains("<token>"), "{m}");
    }

    #[test]
    fn secret_keys() {
        assert!(is_secret_key("dbpassword"));
        assert!(is_secret_key("passwordsalt"));
        assert!(is_secret_key("mail_smtppassword"));
        assert!(is_secret_key("instanceid"));
        assert!(!is_secret_key("dbhost"));
    }

    #[test]
    fn canaries() {
        let mut c = Canaries::default();
        c.add("cloud.example.com");
        c.add("on");
        assert_eq!(c.len(), 1);
        assert_eq!(c.found_in("see CLOUD.example.com"), vec![0]);
    }
}
