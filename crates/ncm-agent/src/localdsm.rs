//! Talking to the DSM of this NAS: confirming a password (with 2-step
//! code) and reading the fingerprint of its certificate for pairing.
//!
//! `curl` and `openssl` of DSM are used; the password goes through stdin,
//! never through the command line.

use std::io::Write;
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

/// Base address of DSM's Web API seen from the NAS itself.
pub fn base() -> String {
    std::env::var("NCM_DSM_URL").unwrap_or_else(|_| "https://127.0.0.1:5001".into())
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn post(form: &str) -> Result<serde_json::Value, String> {
    let url = format!("{}/webapi/entry.cgi", base());
    let mut child = Command::new("curl")
        .args([
            "-s",
            "-k",
            "--max-time",
            "30",
            "-X",
            "POST",
            "-H",
            "Content-Type: application/x-www-form-urlencoded",
            "--data-binary",
            "@-",
            &url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    child.stdin.take().ok_or("stdin")?.write_all(form.as_bytes()).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    serde_json::from_slice(&out.stdout).map_err(|_| "dsm-unreachable".to_string())
}

/// Outcome of a password check.
#[derive(Debug, PartialEq, Eq)]
pub enum Check {
    Ok,
    /// Wrong account or password.
    Wrong,
    /// The account needs a 2-step code.
    NeedsCode,
    /// The code was wrong.
    WrongCode,
    /// DSM blocked the address or account.
    Blocked,
    Error(String),
}

/// Signs in to DSM and out again: proves the password (and code) now.
pub fn check_password(user: &str, password: &str, otp: Option<&str>) -> Check {
    let mut form = format!(
        "api=SYNO.API.Auth&version=6&method=login&session=NCManagerConfirm&format=sid&account={}&passwd={}",
        encode(user),
        encode(password)
    );
    if let Some(code) = otp.filter(|c| !c.is_empty()) {
        form.push_str(&format!("&otp_code={}", encode(code)));
    }
    let answer = match post(&form) {
        Ok(v) => v,
        Err(e) => return Check::Error(e),
    };
    if answer.get("success").and_then(serde_json::Value::as_bool) == Some(true) {
        if let Some(sid) = answer.pointer("/data/sid").and_then(serde_json::Value::as_str) {
            let _ = post(&format!("api=SYNO.API.Auth&version=6&method=logout&session=NCManagerConfirm&_sid={}", encode(sid)));
        }
        return Check::Ok;
    }
    match answer.pointer("/error/code").and_then(serde_json::Value::as_u64) {
        Some(400..=402) => Check::Wrong,
        Some(403) => Check::NeedsCode,
        Some(404) => Check::WrongCode,
        Some(407..=410) => Check::Blocked,
        other => Check::Error(format!("dsm-{}", other.unwrap_or(0))),
    }
}

/// SHA-256 (hex) of the certificate DSM serves on its HTTPS port.
pub fn certificate_pin(host: &str, port: u16) -> Option<String> {
    pin_at(&format!("{host}:{port}"), host)
}

/// The certificate DSM on this NAS shows to whoever asks for `name`; asked
/// locally, so a router that does not send the NAS back to itself is no
/// problem.
pub fn own_certificate_pin(name: &str, port: u16) -> Option<String> {
    pin_at(&format!("127.0.0.1:{port}"), name)
}

fn pin_at(address: &str, name: &str) -> Option<String> {
    let mut args = vec!["s_client", "-connect", address];
    // An IP address is no server name.
    if name.parse::<std::net::IpAddr>().is_err() {
        args.extend(["-servername", name]);
    }
    let s_client = Command::new("openssl").args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&s_client.stdout);
    let start = text.find("-----BEGIN CERTIFICATE-----")?;
    let end = text.find("-----END CERTIFICATE-----")? + "-----END CERTIFICATE-----".len();
    let pem = &text[start..end];
    let b64: String = pem.lines().filter(|l| !l.starts_with("-----")).collect();
    use base64::Engine;
    let der = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    Some(hex::encode(Sha256::digest(der)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_encoding() {
        assert_eq!(encode("a b&c=ä"), "a%20b%26c%3D%C3%A4");
    }
}
