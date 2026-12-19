//! The gateway DSM runs for `/webman/3rdparty/NCManager/api.cgi/<path>`.
//!
//! - Every request needs the header `x-ncm-client` (browsers cannot add it
//!   to cross-site requests) and, if the browser sends an `Origin`, it must
//!   be this NAS.
//! - Without a device signature, DSM's `authenticate.cgi` must confirm the
//!   session (cookie and SynoToken) and the user must be in `administrators`.
//! - The request then goes to the agent's Unix socket with the confirmed
//!   user; the agent checks device signatures itself.
//! - DSM replaces the body of answers that are not 200, so the gateway
//!   always answers 200 and puts the real status into `x-ncm-status`.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::server::{MAX_BODY, gateway};

const AUTHENTICATE: &str = "/usr/syno/synoman/webman/modules/authenticate.cgi";

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

fn respond(status: u16, content_type: &str, body: &[u8], extra: &[(String, String)]) {
    let mut out = std::io::stdout().lock();
    let mut head = format!(
        "Status: 200 OK\r\nContent-Type: {content_type}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: SAMEORIGIN\r\nReferrer-Policy: no-referrer\r\nx-ncm-status: {status}\r\n"
    );
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = out.write_all(head.as_bytes());
    let _ = out.write_all(body);
    let _ = out.flush();
}

fn deny(status: u16, code: &str) {
    let body = serde_json::json!({ "code": code, "message": format!("error-{code}") }).to_string();
    respond(status, "application/json; charset=utf-8", body.as_bytes(), &[]);
}

/// The API path of the request: from `PATH_INFO` or `?p=`.
pub fn api_path(path_info: &str, query: &str) -> Option<(String, String)> {
    let mut rest: Vec<&str> = Vec::new();
    let mut from_query = None;
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        if let Some(p) = pair.strip_prefix("p=") {
            from_query = Some(p.replace("%2F", "/").replace("%2f", "/"));
        } else {
            rest.push(pair);
        }
    }
    let path = if path_info.is_empty() { from_query? } else { path_info.to_string() };
    let ok = path.starts_with("/api/v1/")
        && path.len() < 200
        && !path.contains("..")
        && path.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.".contains(c));
    let query_ok = rest.iter().all(|p| p.len() < 100 && p.chars().all(|c| c.is_ascii_alphanumeric() || "=_-.".contains(c)));
    (ok && query_ok).then(|| (path, rest.join("&")))
}

/// Who DSM says is signed in, if anyone.
fn dsm_user() -> Option<String> {
    let token = env("HTTP_X_SYNO_TOKEN");
    if !token.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        return None;
    }
    for attempt in 0..3u64 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(150 * attempt));
        }
        let out = Command::new(AUTHENTICATE)
            .env("REQUEST_METHOD", "GET")
            .env("QUERY_STRING", format!("SynoToken={token}"))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let user = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !user.is_empty() && user.len() <= 255 && !user.contains(['\n', ':', '\r']) {
            return Some(user);
        }
    }
    None
}

/// The caller's language: what the browser asks for, else the one DSM is set
/// to (the apps send no `Accept-Language`). Empty if neither says anything.
fn caller_language(accept: &str, synoinfo: impl FnOnce() -> String) -> String {
    let code = |v: &str| v.to_ascii_lowercase().chars().take_while(char::is_ascii_lowercase).take(3).collect::<String>();
    let asked = code(accept.trim());
    if !asked.is_empty() {
        return asked;
    }
    let conf = synoinfo();
    let value = |key: &str| {
        conf.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .map(|v| code(v.trim().trim_matches('"')))
            // `def` is "like the browser": the language of DSM's messages counts.
            .filter(|v| !v.is_empty() && v != "def")
    };
    match value("language").or_else(|| value("maillang")).as_deref() {
        Some("ger") => "de".into(),
        Some("enu") => "en".into(),
        Some(other) => other.into(),
        None => String::new(),
    }
}

/// Member of DSM's `administrators` group.
pub fn is_admin(user: &str) -> bool {
    if crate::helper::sys::group_members("administrators").iter().any(|m| m == user) {
        return true;
    }
    Command::new("id")
        .args(["-Gn", user])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().any(|g| g == "administrators"))
}

fn read_body() -> Option<Vec<u8>> {
    let length: usize = env("CONTENT_LENGTH").trim().parse().unwrap_or(0);
    let mut body = Vec::new();
    let input = std::io::stdin().lock();
    if length > MAX_BODY {
        let _ = std::io::copy(&mut input.take(length as u64), &mut std::io::sink());
        return None;
    }
    // DSM keeps stdin open: read exactly CONTENT_LENGTH bytes.
    let _ = input.take(length as u64).read_to_end(&mut body);
    Some(body)
}

/// Forwards to the agent and returns (status, content type, body).
pub fn forward(
    socket: &Path,
    method: &str,
    target: &str,
    headers: &BTreeMap<String, String>,
    body: &[u8],
) -> std::io::Result<(u16, String, Vec<u8>)> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(600)))?;
    let mut req = format!("{method} {target} HTTP/1.1\r\nHost: agent\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
    for (k, v) in headers {
        if !v.contains(['\r', '\n']) {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes())?;
    stream.write_all(body)?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let mut hdrs = [httparse::EMPTY_HEADER; 32];
    let mut resp = httparse::Response::new(&mut hdrs);
    let parsed = resp.parse(&raw).map_err(std::io::Error::other)?;
    let httparse::Status::Complete(offset) = parsed else { return Err(std::io::Error::other("incomplete")) };
    let status = resp.code.unwrap_or(500);
    let content_type = resp
        .headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("content-type"))
        .map_or("application/json".to_string(), |h| String::from_utf8_lossy(h.value).into_owned());
    let chunked = resp
        .headers
        .iter()
        .any(|h| h.name.eq_ignore_ascii_case("transfer-encoding") && String::from_utf8_lossy(h.value).contains("chunked"));
    let body = if chunked { dechunk(&raw[offset..]) } else { raw[offset..].to_vec() };
    Ok((status, content_type, body))
}

fn dechunk(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(line_end) = data.windows(2).position(|w| w == b"\r\n") {
        let size =
            usize::from_str_radix(String::from_utf8_lossy(&data[..line_end]).trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        let start = line_end + 2;
        if data.len() < start + size {
            break;
        }
        out.extend_from_slice(&data[start..start + size]);
        data = &data[(start + size + 2).min(data.len())..];
    }
    out
}

/// Handles one CGI request.
pub fn run(socket: &Path) -> i32 {
    let method = env("REQUEST_METHOD");
    let Some((path, query)) = api_path(&env("PATH_INFO"), &env("QUERY_STRING")) else {
        deny(404, "not-found");
        return 0;
    };
    let Some(body) = read_body() else {
        deny(413, "too-large");
        return 0;
    };
    let client = env("HTTP_X_NCM_CLIENT");
    if client != "dsm-window" && client != "app" {
        deny(403, "client-header");
        return 0;
    }
    let host = env("HTTP_HOST");
    let origin = env("HTTP_ORIGIN");
    if !origin.is_empty() && origin != format!("https://{host}") && origin != format!("http://{host}") {
        deny(403, "origin");
        return 0;
    }
    let mut headers = BTreeMap::new();
    for (name, var) in [
        (ncm_api::headers::CLIENT, "HTTP_X_NCM_CLIENT"),
        (ncm_api::headers::DEVICE, "HTTP_X_NCM_DEVICE"),
        (ncm_api::headers::TIME, "HTTP_X_NCM_TIME"),
        (ncm_api::headers::NONCE, "HTTP_X_NCM_NONCE"),
        (ncm_api::headers::SIGNATURE, "HTTP_X_NCM_SIGNATURE"),
        ("content-type", "CONTENT_TYPE"),
    ] {
        let v = env(var);
        if !v.is_empty() && v.len() < 512 {
            headers.insert(name.to_string(), v);
        }
    }
    headers.insert(gateway::REMOTE.into(), env("REMOTE_ADDR"));
    let dsm = || std::fs::read_to_string("/etc/synoinfo.conf").unwrap_or_default();
    headers.insert(gateway::LANG.into(), caller_language(&env("HTTP_ACCEPT_LANGUAGE"), dsm));
    if !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c)) {
        headers.insert(gateway::URL.into(), format!("https://{host}{}", env("SCRIPT_NAME")));
    }
    let open = path == ncm_api::paths::PAIR || path == ncm_api::paths::OPENAPI;
    if !headers.contains_key(ncm_api::headers::DEVICE) && !open {
        let Some(user) = dsm_user() else {
            deny(401, "auth-missing");
            return 0;
        };
        if !is_admin(&user) {
            deny(403, "not-admin");
            return 0;
        }
        headers.insert(gateway::USER.into(), user);
        headers.insert(gateway::ADMIN.into(), "1".into());
    }
    let target = if query.is_empty() { path } else { format!("{path}?{query}") };
    match forward(socket, &method, &target, &headers, &body) {
        Ok((status, content_type, body)) => {
            let mut extra = Vec::new();
            if content_type.contains("gzip") {
                extra.push(("Content-Disposition".to_string(), "attachment; filename=\"diagnostic-report.tar.gz\"".to_string()));
            }
            respond(status, &content_type, &body, &extra);
        }
        Err(_) => deny(503, "agent-unreachable"),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_comes_from_the_browser_then_from_dsm() {
        let dsm = |text: &'static str| move || text.to_string();
        assert_eq!(caller_language("de-DE,de;q=0.9,en;q=0.8", dsm("language=\"enu\"\n")), "de");
        // The apps name no language.
        assert_eq!(caller_language("", dsm("codepage=\"ger\"\nlanguage=\"ger\"\nmaillang=\"enu\"\n")), "de");
        assert_eq!(caller_language("", dsm("language=\"def\"\nmaillang=\"ger\"\n")), "de");
        assert_eq!(caller_language("*", dsm("language=\"enu\"\n")), "en");
        assert_eq!(caller_language("", dsm("language=\"fre\"\n")), "fre");
        assert_eq!(caller_language("", dsm("language=\"def\"\nmaillang=\"def\"\n")), "");
        assert_eq!(caller_language("", dsm("")), "");
    }

    #[test]
    fn paths() {
        assert_eq!(api_path("/api/v1/info", ""), Some(("/api/v1/info".into(), String::new())));
        assert_eq!(api_path("", "p=/api/v1/instances&x=1"), Some(("/api/v1/instances".into(), "x=1".into())));
        assert_eq!(api_path("/api/v1/../etc", ""), None);
        assert_eq!(api_path("/etc/passwd", ""), None);
        assert_eq!(api_path("/api/v1/x", "a=<script>"), None);
        assert_eq!(api_path("/api/v1/instances/abc/check", "deep=true"), Some(("/api/v1/instances/abc/check".into(), "deep=true".into())));
    }

    #[test]
    fn chunked_bodies() {
        assert_eq!(dechunk(b"3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n"), b"abcde");
    }
}
