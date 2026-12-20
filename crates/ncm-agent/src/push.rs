//! Messages for paired Android devices.
//!
//! The NAS keeps the messages and only nudges the device: a Web Push
//! request without any content, signed with a key of this NAS (VAPID,
//! RFC 8292), to Google's push service, which every Android device with
//! Google services listens to. The app then fetches what is new over its
//! paired connection. Google learns that this NAS has something to tell
//! this app installation and when, nothing else. No Google project, account
//! or file is involved: the device subscribes to the key of its NAS.

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ncm_api::{Message, MessageKind};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding};
use serde::{Deserialize, Serialize};

use crate::app::App;

const CURL: &str = "/usr/bin/curl";
/// The only place a nudge ever goes to.
const ORIGIN: &str = "https://fcm.googleapis.com";
/// Messages kept for devices that fetch late.
const KEPT: usize = 50;
/// Seconds Google holds a nudge for a device that is off.
const TTL: u32 = 7 * 86400;

/// Where a device is nudged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub token: String,
    pub since: u64,
}

/// A stored message; `device` limits a test to the one that asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stored {
    #[serde(flatten)]
    pub message: Message,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

/// How a nudge went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Ok,
    /// The app is gone or has a new token: never again to this one.
    Gone,
    /// No internet, or Google does not take it now.
    Failed,
}

/// Sends nudges; tests count them instead.
pub trait Nudge: Send + Sync {
    fn send(&self, token: &str, authorization: &str) -> Sent;
}

/// DSM's `curl`: the agent carries no TLS library. The token and the
/// signature go through stdin, not onto a command line others can see.
pub struct CurlNudge;

impl Nudge for CurlNudge {
    fn send(&self, token: &str, authorization: &str) -> Sent {
        if !valid_token(token) {
            return Sent::Gone;
        }
        let config = format!(
            "url = \"{ORIGIN}/fcm/send/{token}\"\nheader = \"Authorization: {authorization}\"\nheader = \"TTL: {TTL}\"\nheader = \"Urgency: high\"\nheader = \"Topic: news\"\n"
        );
        let child = Command::new(CURL)
            .args([
                "-sS",
                "--proto",
                "=https",
                "--max-time",
                "30",
                "-X",
                "POST",
                "-d",
                "",
                "-o",
                "/dev/null",
                "-w",
                "%{http_code}",
                "-K",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return Sent::Failed };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(config.as_bytes());
        }
        let status = child.wait_with_output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        outcome(&status)
    }
}

fn outcome(status: &str) -> Sent {
    match status {
        "200" | "201" | "202" => Sent::Ok,
        // 400 and 403: the token does not belong to this key (any more).
        "400" | "403" | "404" | "410" => Sent::Gone,
        _ => Sent::Failed,
    }
}

/// A registration token of Google's push service. It becomes part of an
/// address, so nothing but its own letters may be in it.
pub fn valid_token(token: &str) -> bool {
    (20..=512).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-:".contains(&b))
}

/// The key devices subscribe to, made once. A new one would silence every
/// device until its app is opened again.
fn key(app: &App) -> std::io::Result<SigningKey> {
    let path = app.paths.var.join("push.pem");
    if let Ok(pem) = std::fs::read_to_string(&path)
        && let Ok(k) = SigningKey::from_pkcs8_pem(&pem)
    {
        return Ok(k);
    }
    let new = loop {
        use rand_core::RngCore;
        let mut bytes = [0u8; 32];
        rand_core::OsRng.fill_bytes(&mut bytes);
        if let Ok(k) = SigningKey::from_slice(&bytes) {
            break k;
        }
    };
    let pem = new.to_pkcs8_pem(LineEnding::LF).map_err(std::io::Error::other)?;
    crate::state::write_atomic(&path, pem.as_bytes(), 0o600)?;
    Ok(new)
}

fn public(key: &SigningKey) -> String {
    URL_SAFE_NO_PAD.encode(key.verifying_key().to_sec1_point(false).as_bytes())
}

/// The public key as the app hands it to Google's services on the device.
pub fn public_key(app: &App) -> std::io::Result<String> {
    // One key, even when two devices ask at once.
    let _one = app.push_lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    key(app).map(|k| public(&k))
}

/// The `Authorization` of a request (RFC 8292): who sends, to whom, until when.
fn authorization(key: &SigningKey, now: u64) -> String {
    let part = |v: serde_json::Value| URL_SAFE_NO_PAD.encode(v.to_string());
    let text = format!(
        "{}.{}",
        part(serde_json::json!({ "typ": "JWT", "alg": "ES256" })),
        part(serde_json::json!({ "aud": ORIGIN, "exp": now + 12 * 3600, "sub": env!("CARGO_PKG_REPOSITORY") }))
    );
    let signature: Signature = key.sign(text.as_bytes());
    format!("vapid t={text}.{}, k={}", URL_SAFE_NO_PAD.encode(signature.to_bytes()), public(key))
}

/// Keeps a message and nudges the devices, without making the caller wait.
pub fn tell(app: &Arc<App>, kind: MessageKind, names: Vec<String>, count: u32) {
    store(app, kind, names, count, None);
    let app = Arc::clone(app);
    std::thread::spawn(move || {
        if nudge(&app, None) == Some(Sent::Failed) {
            // The internet may be back in a few minutes; after that the
            // message waits for the next one or for the app to be opened.
            std::thread::sleep(std::time::Duration::from_secs(300));
            nudge(&app, None);
        }
    });
}

fn signed_up(app: &App, device: &str) -> bool {
    let store = app.devices.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    store.devices.iter().any(|d| d.device.id == device && d.push.is_some())
}

/// Whether Google still knows the sign-up of a device: a nudge there is no
/// message for. The device asks, finds nothing new and shows nothing.
pub fn check(app: &App, device: &str) -> Option<Sent> {
    nudge(app, Some(device))
}

/// A message only for the device that asks, sent at once.
pub fn test(app: &App, device: &str) -> Option<Sent> {
    if !signed_up(app, device) {
        return None;
    }
    store(app, MessageKind::Test, Vec::new(), 0, Some(device.to_string()));
    nudge(app, Some(device))
}

fn store(app: &App, kind: MessageKind, names: Vec<String>, count: u32, device: Option<String>) {
    app.store.write(|s| {
        s.message_last += 1;
        let message = Message { id: s.message_last, time: ncm_core::now(), kind, names, count };
        s.messages.push(Stored { message, device });
        let surplus = s.messages.len().saturating_sub(KEPT);
        s.messages.drain(..surplus);
    });
}

/// Messages after `after` for a caller, oldest first.
pub fn after(app: &App, after: u64, device: Option<&str>) -> Vec<Message> {
    app.store.read(|s| {
        s.messages
            .iter()
            .filter(|m| m.message.id > after && m.device.as_deref().is_none_or(|d| device == Some(d)))
            .map(|m| m.message.clone())
            .collect()
    })
}

/// Nudges the devices that want it (or one). Answers the worst outcome;
/// `None` if there was nobody to nudge.
fn nudge(app: &App, only: Option<&str>) -> Option<Sent> {
    let now = ncm_core::now();
    let targets: Vec<(String, String)> = {
        let store = app.devices.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        store
            .devices
            .iter()
            .filter(|d| d.device.expires_at > now && only.is_none_or(|o| o == d.device.id))
            .filter_map(|d| d.push.as_ref().map(|p| (d.device.id.clone(), p.token.clone())))
            .collect()
    };
    // Without remote access the app could not fetch anything.
    if targets.is_empty() || !app.store.read(|s| s.settings.remote_access) {
        return None;
    }
    let authorization = authorization(&key(app).ok()?, now);
    let mut worst = Sent::Ok;
    for (id, token) in targets {
        match app.nudge.send(&token, &authorization) {
            Sent::Ok => {}
            Sent::Gone => {
                set_target(app, &id, Some(&token), None);
                worst = if worst == Sent::Failed { worst } else { Sent::Gone };
            }
            Sent::Failed => worst = Sent::Failed,
        }
    }
    Some(worst)
}

/// Sets or removes a device's target; with `expected` only if it still is
/// that one. Answers whether the device exists.
pub fn set_target(app: &App, device: &str, expected: Option<&str>, token: Option<&str>) -> bool {
    let mut store = app.devices.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(d) = store.devices.iter_mut().find(|d| d.device.id == device) else { return false };
    if expected.is_some() && d.push.as_ref().map(|p| p.token.as_str()) != expected {
        return true;
    }
    d.push = token.map(|t| Target { token: t.into(), since: ncm_core::now() });
    d.device.notifications = d.push.is_some();
    let _ = store.save(&app.paths.devices());
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;

    #[test]
    fn requests_are_signed_for_google_only() {
        let key = SigningKey::from_slice(&[7; 32]).unwrap();
        let a = authorization(&key, 1_000_000);
        let rest = a.strip_prefix("vapid t=").unwrap();
        let (jwt, k) = rest.split_once(", k=").unwrap();
        assert_eq!(k, public(&key));
        // An uncompressed point: 65 bytes, starting with 4.
        let point = URL_SAFE_NO_PAD.decode(k).unwrap();
        assert_eq!((point.len(), point[0]), (65, 4));
        let (text, signature) = jwt.rsplit_once('.').unwrap();
        let signature = Signature::from_slice(&URL_SAFE_NO_PAD.decode(signature).unwrap()).unwrap();
        key.verifying_key().verify(text.as_bytes(), &signature).unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(text.split_once('.').unwrap().1).unwrap()).unwrap();
        assert_eq!(claims["aud"], "https://fcm.googleapis.com");
        // At most 24 hours are allowed.
        assert_eq!(claims["exp"], 1_000_000 + 43_200);
        assert!(claims["sub"].as_str().unwrap().starts_with("https://"));
    }

    #[test]
    fn a_token_cannot_change_the_address() {
        assert!(valid_token("dGhpcyBpcyBhIHRva2Vu:APA91bF-x_yz0123456789"));
        for bad in [
            "",
            "short",
            "aaaaaaaaaaaaaaaaaaaaaaaa/../x",
            "aaaaaaaaaaaaaaaaaaaaaaaa\"\nurl = x",
            "aaaaaaaaaaaaaaaaaaaaaaaa?x=1",
            &"a".repeat(600),
        ] {
            assert!(!valid_token(bad), "{bad}");
        }
    }

    #[test]
    fn answers_of_the_push_service() {
        assert_eq!(outcome("201"), Sent::Ok);
        for gone in ["404", "410", "403"] {
            assert_eq!(outcome(gone), Sent::Gone);
        }
        for later in ["", "000", "429", "500", "503"] {
            assert_eq!(outcome(later), Sent::Failed);
        }
    }
}
