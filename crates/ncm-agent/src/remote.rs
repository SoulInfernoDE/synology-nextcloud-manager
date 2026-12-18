//! The old NAS of a move, reached as a paired device.
//!
//! The new NAS pairs with the old one like an app: a one-time code from the
//! old NAS's window, a P-256 key of its own and the old NAS's certificate
//! pinned. Requests are signed like the apps sign them and sent with DSM's
//! `curl`, which checks the pinned public key (`--pinnedpubkey`); the agent
//! itself carries no TLS library. The private key lives in a file only the
//! package user reads and is removed with the source.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ncm_api::{ApiError, PairAnswer, PairingPayload, headers};
use ncm_core::pairing;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::app::App;

const CURL: &str = "/usr/bin/curl";

/// A paired old NAS, as stored (without its key).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSource {
    pub id: String,
    /// Host name or address of the old NAS.
    pub host: String,
    /// Address of its API.
    pub url: String,
    /// `curl --pinnedpubkey` value; empty only for a local test source.
    #[serde(default)]
    pub curl_pin: String,
    pub device_id: String,
    pub user: String,
    pub created_at: u64,
    pub expires_at: u64,
}

impl StoredSource {
    pub fn summary(&self) -> ncm_api::MoveSource {
        ncm_api::MoveSource {
            id: self.id.clone(),
            host: self.host.clone(),
            user: self.user.clone(),
            created_at: self.created_at,
            expires_at: self.expires_at,
        }
    }
}

fn key_dir(app: &App) -> PathBuf {
    app.paths.var.join("move-sources")
}

fn key_path(app: &App, id: &str) -> PathBuf {
    key_dir(app).join(format!("{id}.key"))
}

fn fail(code: &str) -> ApiError {
    ApiError::new(code, &format!("error-{code}"))
}

/// The certificate the NAS at `host:port` presents (DER), read with DSM's
/// `openssl` like the pairing code's own pin.
pub fn certificate(host: &str, port: u16) -> Option<Vec<u8>> {
    let out = Command::new("openssl")
        .args(["s_client", "-connect", &format!("{host}:{port}"), "-servername", host])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let start = text.find("-----BEGIN CERTIFICATE-----")?;
    let end = text[start..].find("-----END CERTIFICATE-----")? + start;
    let b64: String = text[start..end].lines().filter(|l| !l.starts_with("-----")).collect();
    STANDARD.decode(b64.trim()).ok()
}

/// Whether an address is a local test source (only with the agent's test switch).
fn local_test_url(app: &App, url: &str) -> bool {
    app.allow_http_sources && url.starts_with("http://127.0.0.1:") && url.ends_with(pairing::GATEWAY)
}

/// One request with `curl`: status (`x-ncm-status` of the gateway) and body.
fn curl(
    url: &str,
    method: &str,
    extra: &[(String, String)],
    body: Option<&[u8]>,
    pin: &str,
    timeout: u64,
) -> Result<(u16, Vec<u8>), ApiError> {
    let mut cmd = Command::new(CURL);
    cmd.args(["-sS", "--max-time", &timeout.to_string(), "-X", method, "-D", "-", "-H", "Expect:"]);
    cmd.args(["-H", &format!("{}: app", headers::CLIENT)]);
    if pin.is_empty() {
        cmd.args(["--proto", "=http"]);
    } else {
        // -k leaves out the CA and name checks; the pinned key is still checked.
        cmd.args(["--proto", "=https", "-k", "--pinnedpubkey", pin]);
    }
    for (k, v) in extra {
        cmd.args(["-H", &format!("{k}: {v}")]);
    }
    if body.is_some() {
        cmd.args(["-H", "Content-Type: application/json", "--data-binary", "@-"]);
    }
    cmd.args(["--url", url]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|_| fail("move-source-unreachable"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // Write and close, so curl sees the end of the body.
        let _ = stdin.write_all(body.unwrap_or_default());
    }
    let out = child.wait_with_output().map_err(|_| fail("move-source-unreachable"))?;
    if !out.status.success() {
        // 60: certificate, 90: pinned key does not match.
        let code = if matches!(out.status.code(), Some(58 | 60 | 90)) { "move-source-pin" } else { "move-source-unreachable" };
        return Err(fail(code).with("detail", ncm_core::secrets::mask_and_shorten(&String::from_utf8_lossy(&out.stderr), 300)));
    }
    parse_response(&out.stdout).ok_or_else(|| fail("move-source-protocol"))
}

/// Splits `curl -D -` output into the status and the body; with several
/// header blocks (redirects are not followed, `100 Continue` is switched
/// off) the last one counts.
pub fn parse_response(raw: &[u8]) -> Option<(u16, Vec<u8>)> {
    let mut rest = raw;
    let status;
    loop {
        let end = rest.windows(4).position(|w| w == b"\r\n\r\n")?;
        let head = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 4..];
        let mut lines = head.lines();
        let first = lines.next()?;
        let mut code: u16 = first.split_whitespace().nth(1)?.parse().ok()?;
        for line in lines {
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("x-ncm-status")
            {
                code = v.trim().parse().ok()?;
            }
        }
        if !(rest.starts_with(b"HTTP/") && (100..200).contains(&code)) {
            status = code;
            break;
        }
    }
    Some((status, rest.to_vec()))
}

/// Pairs this NAS with the NAS of `payload` (the pairing code's JSON).
pub fn pair(app: &App, payload: &str, name: &str) -> Result<StoredSource, ApiError> {
    let p: PairingPayload = serde_json::from_str(payload.trim()).map_err(|_| fail("move-source-code"))?;
    if p.v != 1 || p.code.is_empty() || p.code.len() > 128 {
        return Err(fail("move-source-code"));
    }
    let (host, curl_pin) = if local_test_url(app, &p.url) {
        ("127.0.0.1".to_string(), String::new())
    } else {
        let (host, port) = pairing::api_address(&p.url).ok_or_else(|| fail("move-source-code"))?;
        let der = certificate(&host, port).ok_or_else(|| fail("move-source-unreachable"))?;
        // The certificate must be the one the old NAS named in its code.
        if p.pin.is_empty() || !pairing::certificate_pin(&der).eq_ignore_ascii_case(&p.pin) {
            return Err(fail("move-source-pin"));
        }
        (host, pairing::curl_pin(&der).ok_or_else(|| fail("move-source-pin"))?)
    };
    let key = random_key();
    let public_key = URL_SAFE_NO_PAD.encode(key.verifying_key().to_sec1_point(false).as_bytes());
    let body = serde_json::to_vec(&json!({ "code": p.code, "name": name, "public_key": public_key, "purpose": "move" }))
        .map_err(|_| fail("internal"))?;
    let (status, raw) = curl(&format!("{}/api/v1/pair", p.url), "POST", &[], Some(&body), &curl_pin, 60)?;
    if status != 200 {
        return Err(remote_error(status, &raw));
    }
    let answer: PairAnswer = serde_json::from_slice(&raw).map_err(|_| fail("move-source-protocol"))?;
    if !pairing::valid_remote_id(&answer.device_id) {
        return Err(fail("move-source-protocol"));
    }
    let id = crate::auth::random_token(9).replace(['-', '_'], "x");
    let source = StoredSource {
        id: id.clone(),
        host,
        url: p.url,
        curl_pin,
        device_id: answer.device_id,
        user: answer.user,
        created_at: ncm_core::now(),
        expires_at: answer.expires_at,
    };
    std::fs::create_dir_all(key_dir(app)).map_err(|_| fail("internal"))?;
    crate::state::write_atomic(&key_path(app, &id), hex::encode(key.to_bytes()).as_bytes(), 0o600).map_err(|_| fail("internal"))?;
    Ok(source)
}

fn random_key() -> p256::ecdsa::SigningKey {
    use rand_core::RngCore;
    loop {
        let mut bytes = [0u8; 32];
        rand_core::OsRng.fill_bytes(&mut bytes);
        if let Ok(key) = p256::ecdsa::SigningKey::from_slice(&bytes) {
            return key;
        }
    }
}

fn remote_error(status: u16, raw: &[u8]) -> ApiError {
    let v: Value = serde_json::from_slice(raw).unwrap_or(Value::Null);
    let code = v.get("code").and_then(Value::as_str).unwrap_or("move-source-error");
    let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(64).collect();
    let mut e = fail("move-source-error").with("remote", code.clone()).with("status", status.to_string());
    if code == "step-up-required" || code.starts_with("step-up-") {
        e.code = format!("move-source-{code}");
        e.message = format!("error-{code}");
    }
    e
}

/// A paired old NAS with its key, ready for signed requests.
pub struct Remote {
    pub source: StoredSource,
    key: p256::ecdsa::SigningKey,
}

impl Remote {
    pub fn open(app: &App, id: &str) -> Result<Self, ApiError> {
        let source = app.store.read(|s| s.move_sources.iter().find(|x| x.id == id).cloned()).ok_or_else(|| fail("not-found"))?;
        let text = std::fs::read_to_string(key_path(app, id)).map_err(|_| fail("move-source-key"))?;
        let bytes = hex::decode(text.trim()).map_err(|_| fail("move-source-key"))?;
        let key = p256::ecdsa::SigningKey::from_slice(&bytes).map_err(|_| fail("move-source-key"))?;
        Ok(Self { source, key })
    }

    /// A signed request to the old NAS's API; answers the status and JSON.
    pub fn call(&self, method: &str, path: &str, body: Option<&Value>, timeout: u64) -> Result<(u16, Value), ApiError> {
        use p256::ecdsa::signature::Signer as _;
        if !path.starts_with("/api/v1/") || path.contains("..") {
            return Err(fail("invalid"));
        }
        let bytes = body.map(|b| serde_json::to_vec(b).unwrap_or_default()).unwrap_or_default();
        let time = ncm_core::now();
        let nonce = crate::auth::random_token(18);
        let text = ncm_api::canonical_request(method, path, time, &nonce, &hex::encode(Sha256::digest(&bytes)));
        let signature: p256::ecdsa::Signature = self.key.sign(text.as_bytes());
        let extra = vec![
            (headers::DEVICE.to_string(), self.source.device_id.clone()),
            (headers::TIME.to_string(), time.to_string()),
            (headers::NONCE.to_string(), nonce),
            (headers::SIGNATURE.to_string(), URL_SAFE_NO_PAD.encode(signature.to_bytes())),
        ];
        let url = format!("{}{path}", self.source.url);
        let (status, raw) = curl(&url, method, &extra, body.map(|_| bytes.as_slice()), &self.source.curl_pin, timeout)?;
        let v = serde_json::from_slice(&raw).unwrap_or(Value::Null);
        Ok((status, v))
    }

    /// Like [`Remote::call`], but anything but 200 is an error.
    pub fn json(&self, method: &str, path: &str, body: Option<&Value>, timeout: u64) -> Result<Value, ApiError> {
        let (status, v) = self.call(method, path, body, timeout)?;
        if status == 200 { Ok(v) } else { Err(remote_error(status, serde_json::to_vec(&v).unwrap_or_default().as_slice())) }
    }
}

/// Removes a source: the old NAS forgets the device (if it answers), the
/// key file goes, the entry goes. Answers whether the old NAS confirmed;
/// if not, the pairing there ends at its expiry or by hand.
pub fn remove(app: &App, id: &str) -> Result<bool, ApiError> {
    let revoked = Remote::open(app, id).is_ok_and(|remote| {
        remote
            .call("DELETE", &format!("/api/v1/devices/{}", remote.source.device_id), None, 30)
            .is_ok_and(|(status, v)| status == 200 && v.get("removed").and_then(Value::as_bool) == Some(true))
    });
    let _ = std::fs::remove_file(key_path(app, id));
    app.store.write(|s| s.move_sources.retain(|x| x.id != id));
    Ok(revoked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responses_are_split() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nx-ncm-status: 403\r\n\r\n{\"code\":\"x\"}";
        assert_eq!(parse_response(raw), Some((403, b"{\"code\":\"x\"}".to_vec())));
        let raw = b"HTTP/2 200\r\ncontent-type: application/json\r\n\r\n[]";
        assert_eq!(parse_response(raw), Some((200, b"[]".to_vec())));
        let raw = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nX-NCM-Status: 201\r\n\r\nbody\r\n\r\nmore";
        assert_eq!(parse_response(raw), Some((201, b"body\r\n\r\nmore".to_vec())));
        assert_eq!(parse_response(b"garbage"), None);
    }

    #[test]
    fn remote_errors_keep_only_a_code() {
        let e = remote_error(403, br#"{"code":"step-up-required","message":"error-step-up-required"}"#);
        assert_eq!((e.code.as_str(), e.message.as_str()), ("move-source-step-up-required", "error-step-up-required"));
        let e = remote_error(500, br#"{"code":"<script>bad</script>"}"#);
        assert_eq!(e.code, "move-source-error");
        assert_eq!(e.args.get("remote").map(String::as_str), Some("scriptbadscript"));
    }
}
