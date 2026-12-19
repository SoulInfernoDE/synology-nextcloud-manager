//! Who is asking: DSM sessions (checked by the gateway), paired devices
//! (checked here), confirmation of the password before dangerous actions,
//! and limits against guessing and flooding.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ncm_api::{AuthMode, PairingOffer};
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::state::{DeviceStore, StoredDevice};

/// How far the clock of a device may be off.
pub const CLOCK_SKEW: u64 = 300;
/// How long a confirmed password counts.
pub const STEP_UP_SECONDS: u64 = 300;
/// How long a pairing code is valid.
pub const PAIRING_SECONDS: u64 = 600;

/// The caller of a request, after authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub user: String,
    pub mode: AuthMode,
    /// Device id, or the DSM session's identity.
    pub key: String,
    pub device_name: Option<String>,
    pub from: String,
    pub language: String,
}

impl Caller {
    pub fn via(&self) -> String {
        match (&self.mode, &self.device_name) {
            (AuthMode::Device, Some(name)) => format!("device:{name}"),
            (AuthMode::Device, None) => "device".into(),
            (AuthMode::DsmSession, _) => "dsm_session".into(),
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum AuthError {
    #[error("not signed in")]
    Missing,
    #[error("unknown or revoked device")]
    UnknownDevice,
    #[error("device expired")]
    Expired,
    #[error("bad signature")]
    BadSignature,
    #[error("request too old or from the future")]
    Clock,
    #[error("request replayed")]
    Replay,
    #[error("remote access is off")]
    RemoteOff,
}

impl AuthError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Missing => "auth-missing",
            Self::UnknownDevice => "auth-unknown-device",
            Self::Expired => "auth-device-expired",
            Self::BadSignature => "auth-bad-signature",
            Self::Clock => "auth-clock",
            Self::Replay => "auth-replay",
            Self::RemoteOff => "auth-remote-off",
        }
    }
}

/// A signed request of a device.
pub struct SignedRequest<'a> {
    pub device: &'a str,
    pub time: u64,
    pub nonce: &'a str,
    pub signature: &'a str,
    pub method: &'a str,
    pub path: &'a str,
    pub body: &'a [u8],
}

/// Checks the signature of a device request against its stored key.
pub fn verify_device(store: &DeviceStore, req: &SignedRequest<'_>, now: u64) -> Result<StoredDevice, AuthError> {
    let stored = store.devices.iter().find(|d| d.device.id == req.device).ok_or(AuthError::UnknownDevice)?;
    if stored.device.expires_at < now {
        return Err(AuthError::Expired);
    }
    if req.time + CLOCK_SKEW < now || req.time > now + CLOCK_SKEW {
        return Err(AuthError::Clock);
    }
    if req.nonce.len() < 16 || req.nonce.len() > 64 || !req.nonce.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(AuthError::BadSignature);
    }
    let key_bytes = URL_SAFE_NO_PAD.decode(&stored.public_key).map_err(|_| AuthError::UnknownDevice)?;
    let key = VerifyingKey::from_sec1_bytes(&key_bytes).map_err(|_| AuthError::UnknownDevice)?;
    let sig_bytes = URL_SAFE_NO_PAD.decode(req.signature).map_err(|_| AuthError::BadSignature)?;
    let signature = Signature::from_slice(&sig_bytes).map_err(|_| AuthError::BadSignature)?;
    let body_hash = hex::encode(Sha256::digest(req.body));
    let text = ncm_api::canonical_request(req.method, req.path, req.time, req.nonce, &body_hash);
    key.verify(text.as_bytes(), &signature).map_err(|_| AuthError::BadSignature)?;
    Ok(stored.clone())
}

/// Checks that a public key is a valid P-256 point.
pub fn valid_public_key(b64: &str) -> bool {
    URL_SAFE_NO_PAD.decode(b64).ok().is_some_and(|bytes| VerifyingKey::from_sec1_bytes(&bytes).is_ok())
}

/// Nonces seen in the last [`CLOCK_SKEW`] × 2 seconds.
#[derive(Debug, Default)]
pub struct Nonces {
    #[allow(clippy::type_complexity)]
    seen: Mutex<(HashMap<String, u64>, VecDeque<(u64, String)>)>,
}

impl Nonces {
    /// False if the nonce was used before.
    pub fn fresh(&self, device: &str, nonce: &str, now: u64) -> bool {
        let mut guard = self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (map, order) = &mut *guard;
        while let Some((t, _)) = order.front() {
            if *t + 2 * CLOCK_SKEW < now {
                if let Some((_, key)) = order.pop_front() {
                    map.remove(&key);
                }
            } else {
                break;
            }
        }
        let key = format!("{device}:{nonce}");
        if map.contains_key(&key) {
            return false;
        }
        map.insert(key.clone(), now);
        order.push_back((now, key));
        true
    }
}

/// Token buckets per key: `rate` requests per second, up to `burst` at once.
#[derive(Debug)]
pub struct RateLimit {
    rate: f64,
    burst: f64,
    buckets: Mutex<HashMap<String, (f64, Instant)>>,
}

impl RateLimit {
    pub fn new(rate: f64, burst: f64) -> Self {
        Self { rate, burst, buckets: Mutex::new(HashMap::new()) }
    }

    pub fn allow(&self, key: &str) -> bool {
        let mut buckets = self.buckets.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = Instant::now();
        if buckets.len() > 10_000 {
            buckets.retain(|_, (_, t)| now.duration_since(*t) < Duration::from_secs(600));
        }
        let (tokens, last) = buckets.entry(key.to_string()).or_insert((self.burst, now));
        let elapsed = now.duration_since(*last).as_secs_f64();
        *tokens = (*tokens + elapsed * self.rate).min(self.burst);
        *last = now;
        if *tokens >= 1.0 {
            *tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Failed attempts in a window (password confirmations, pairing codes).
#[derive(Debug, Default)]
pub struct Attempts {
    failures: Mutex<HashMap<String, Vec<u64>>>,
}

impl Attempts {
    pub const LIMIT: usize = 5;
    pub const WINDOW: u64 = 900;

    pub fn blocked(&self, key: &str, now: u64) -> bool {
        let mut map = self.failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let list = map.entry(key.to_string()).or_default();
        list.retain(|t| t + Self::WINDOW > now);
        list.len() >= Self::LIMIT
    }

    pub fn fail(&self, key: &str, now: u64) {
        let mut map = self.failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        map.entry(key.to_string()).or_default().push(now);
    }

    pub fn clear(&self, key: &str) {
        let mut map = self.failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        map.remove(key);
    }
}

/// Confirmed passwords: caller key → valid until.
#[derive(Debug, Default)]
pub struct StepUps {
    until: Mutex<HashMap<String, u64>>,
}

impl StepUps {
    pub fn grant(&self, key: &str, now: u64) -> u64 {
        let until = now + STEP_UP_SECONDS;
        self.until.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key.to_string(), until);
        until
    }

    pub fn until(&self, key: &str) -> u64 {
        self.until.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(key).copied().unwrap_or(0)
    }

    pub fn valid(&self, key: &str, now: u64) -> bool {
        self.until(key) > now
    }
}

/// Open pairing offers: code hash → (user, expiry).
#[derive(Debug, Default)]
pub struct Pairings {
    open: Mutex<HashMap<String, (String, u64)>>,
}

impl Pairings {
    /// A new one-time code for `user`.
    pub fn offer(&self, user: &str, url: &str, pin: &str, ways: ncm_api::ConnectionInfo, now: u64) -> PairingOffer {
        let code = random_token(20);
        let expires_at = now + PAIRING_SECONDS;
        let hash = hex::encode(Sha256::digest(code.as_bytes()));
        self.open.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(hash, (user.to_string(), expires_at));
        let payload = ncm_api::PairingPayload {
            v: 1,
            url: url.into(),
            pin: pin.into(),
            code: code.clone(),
            addresses: ways.local.into_iter().chain(ways.internet).collect(),
            pins: ways.pins.into_iter().filter(|p| p != pin).collect(),
        };
        PairingOffer { qr: serde_json::to_string(&payload).unwrap_or_default(), code, expires_at }
    }

    /// Takes a code: the user it was made for, once.
    pub fn redeem(&self, code: &str, now: u64) -> Option<String> {
        let hash = hex::encode(Sha256::digest(code.as_bytes()));
        let mut open = self.open.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        open.retain(|_, (_, exp)| *exp > now);
        open.remove(&hash).map(|(user, _)| user)
    }
}

/// A random URL-safe token of `bytes` random bytes.
pub fn random_token(bytes: usize) -> String {
    use rand_core::RngCore;
    let mut buf = vec![0u8; bytes];
    rand_core::OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncm_api::Device;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::signature::Signer;

    fn device(key: &SigningKey, expires_at: u64) -> DeviceStore {
        let public = URL_SAFE_NO_PAD.encode(key.verifying_key().to_sec1_point(false).as_bytes());
        DeviceStore {
            devices: vec![StoredDevice {
                device: Device {
                    id: "dev1".into(),
                    name: "Phone".into(),
                    user: "admin".into(),
                    created_at: 0,
                    last_used: None,
                    expires_at,
                    notifications: false,
                },
                public_key: public,
                expires_latest: None,
                push: None,
            }],
        }
    }

    fn sign(key: &SigningKey, time: u64, nonce: &str, body: &[u8]) -> String {
        let text = ncm_api::canonical_request("POST", "/api/v1/info", time, nonce, &hex::encode(Sha256::digest(body)));
        let sig: Signature = key.sign(text.as_bytes());
        URL_SAFE_NO_PAD.encode(sig.to_bytes())
    }

    #[test]
    fn signatures() {
        let key = test_key();
        let store = device(&key, 2_000_000_000);
        let now = 1_900_000_000;
        let nonce = "abcdefghijklmnopq";
        let sig = sign(&key, now, nonce, b"{}");
        let ok = SignedRequest { device: "dev1", time: now, nonce, signature: &sig, method: "POST", path: "/api/v1/info", body: b"{}" };
        assert!(verify_device(&store, &ok, now).is_ok());
        let tampered = SignedRequest { body: b"{\"x\":1}", ..ok };
        assert_eq!(verify_device(&store, &tampered, now).unwrap_err(), AuthError::BadSignature);
        let old = SignedRequest { body: b"{}", ..tampered };
        assert_eq!(verify_device(&store, &old, now + 1000).unwrap_err(), AuthError::Clock);
        let other = test_key();
        let forged = sign(&other, now, nonce, b"{}");
        let bad = SignedRequest { signature: &forged, ..old };
        assert_eq!(verify_device(&store, &bad, now).unwrap_err(), AuthError::BadSignature);
        assert_eq!(verify_device(&device(&key, 10), &ok_req(&sig, now, nonce), now).unwrap_err(), AuthError::Expired);
    }

    #[test]
    fn signatures_cover_the_query() {
        let key = test_key();
        let store = device(&key, 2_000_000_000);
        let now = 1_900_000_000;
        let nonce = "abcdefghijklmnopq";
        let path = "/api/v1/instances/x/adopt?template=lean";
        let text = ncm_api::canonical_request("POST", path, now, nonce, &hex::encode(Sha256::digest(b"{}")));
        let sig: Signature = key.sign(text.as_bytes());
        let sig = URL_SAFE_NO_PAD.encode(sig.to_bytes());
        let req = SignedRequest { device: "dev1", time: now, nonce, signature: &sig, method: "POST", path, body: b"{}" };
        assert!(verify_device(&store, &req, now).is_ok());
        for other in ["/api/v1/instances/x/adopt", "/api/v1/instances/x/adopt?template=many_users"] {
            let changed = SignedRequest { path: other, ..req };
            assert_eq!(verify_device(&store, &changed, now).unwrap_err(), AuthError::BadSignature, "{other}");
        }
    }

    fn test_key() -> SigningKey {
        use rand_core::RngCore;
        loop {
            let mut b = [0u8; 32];
            rand_core::OsRng.fill_bytes(&mut b);
            if let Ok(k) = SigningKey::from_slice(&b) {
                return k;
            }
        }
    }

    fn ok_req<'a>(sig: &'a str, now: u64, nonce: &'a str) -> SignedRequest<'a> {
        SignedRequest { device: "dev1", time: now, nonce, signature: sig, method: "POST", path: "/api/v1/info", body: b"{}" }
    }

    #[test]
    fn nonces_once() {
        let n = Nonces::default();
        assert!(n.fresh("d", "aaaaaaaaaaaaaaaa", 100));
        assert!(!n.fresh("d", "aaaaaaaaaaaaaaaa", 101));
        assert!(n.fresh("d", "aaaaaaaaaaaaaaaa", 100 + 3 * CLOCK_SKEW));
    }

    #[test]
    fn attempts_block() {
        let a = Attempts::default();
        for _ in 0..Attempts::LIMIT {
            assert!(!a.blocked("u", 10));
            a.fail("u", 10);
        }
        assert!(a.blocked("u", 10));
        assert!(!a.blocked("u", 10 + Attempts::WINDOW + 1));
    }

    #[test]
    fn pairing_codes_are_single_use() {
        let p = Pairings::default();
        let offer = p.offer("admin", "https://nas.example.com:5001/x", "ab", ncm_api::ConnectionInfo::default(), 100);
        assert_eq!(p.redeem(&offer.code, 200).as_deref(), Some("admin"));
        assert_eq!(p.redeem(&offer.code, 200), None);
        let late = p.offer("admin", "u", "ab", ncm_api::ConnectionInfo::default(), 100);
        assert_eq!(p.redeem(&late.code, 100 + PAIRING_SECONDS + 1), None);
    }

    #[test]
    fn rate_limit() {
        let r = RateLimit::new(1.0, 3.0);
        assert!(r.allow("a"));
        assert!(r.allow("a"));
        assert!(r.allow("a"));
        assert!(!r.allow("a"));
        assert!(r.allow("b"));
    }
}
