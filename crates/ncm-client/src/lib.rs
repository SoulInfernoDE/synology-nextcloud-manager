//! Client of the Manager for Nextcloud API, for the desktop and Android apps
//! and for other apps that embed the manager.
//!
//! The NAS is reached only through DSM's own HTTPS port, at
//! `/webman/3rdparty/<package>/api.cgi/<path>`. Two ways to authenticate:
//!
//! - **DSM account**: sign in with user, password and 2-step code like DSM's
//!   own login; the session cookie and SynoToken go with every request.
//! - **Paired device**: a one-time code from the DSM window pairs a device
//!   key (ECDSA P-256); every request is signed, so a copied request or
//!   session alone is worth nothing. The private key stays in the caller's
//!   key store (Android Keystore, system keychain); this crate only needs a
//!   [`Signer`].
//!
//! Certificates: a certificate the system trusts passes; otherwise it must
//! match the pinned SHA-256 (from the pairing code or confirmed by the user).

#![forbid(unsafe_code)]

mod pin;

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ncm_api::{PairAnswer, PairRequest, PairingPayload, headers};
use sha2::{Digest, Sha256};

pub use pin::fingerprint;

/// Path of the gateway below DSM's address (the project's own package).
pub const GATEWAY: &str = "/webman/3rdparty/NCManager/api.cgi";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid address")]
    Address,
    #[error("incomplete pairing text")]
    PairingText,
    #[error("the NAS could not be reached: {0}")]
    Network(String),
    #[error("certificate not trusted (SHA-256 {0})")]
    UnknownCertificate(String),
    #[error("certificate changed since pairing (SHA-256 {0})")]
    CertificateChanged(String),
    #[error("DSM sign-in failed ({0})")]
    SignIn(u64),
    #[error("2-step code needed")]
    CodeNeeded,
    #[error("API error {status}: {code}")]
    Api { status: u16, code: String, message: String },
    #[error("invalid answer: {0}")]
    Protocol(String),
    #[error("signing failed")]
    Signing,
}

impl Error {
    /// A locale key for the apps.
    pub fn key(&self) -> String {
        match self {
            Self::Address => "error-address".into(),
            Self::PairingText => "error-pairing-text".into(),
            Self::Network(_) | Self::Protocol(_) => "error-network".into(),
            Self::UnknownCertificate(_) | Self::CertificateChanged(_) => "connect-pin-changed".into(),
            Self::SignIn(400..=402) => "error-step-up-wrong".into(),
            Self::SignIn(404) => "error-step-up-code-wrong".into(),
            Self::SignIn(407..=410) => "error-step-up-blocked".into(),
            Self::SignIn(_) => "error-auth-missing".into(),
            Self::CodeNeeded => "error-step-up-code-needed".into(),
            Self::Api { message, .. } => message.clone(),
            Self::Signing => "error-auth-bad-signature".into(),
        }
    }
}

/// Signs canonical requests with the device key. Implement it with the
/// platform key store; [`SoftwareKey`] keeps the key in memory.
pub trait Signer: Send + Sync {
    /// Public key, SEC1 uncompressed, base64url.
    fn public_key(&self) -> String;
    /// ECDSA P-256 / SHA-256 signature of `data`, fixed 64 bytes.
    fn sign(&self, data: &[u8]) -> Result<Vec<u8>, Error>;
}

/// A device key held in memory (desktop: stored in the system keychain).
pub struct SoftwareKey(p256::ecdsa::SigningKey);

impl SoftwareKey {
    pub fn generate() -> Self {
        Self(random_signing_key())
    }

    /// The secret scalar, for the key store.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.to_bytes().to_vec()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        p256::ecdsa::SigningKey::from_slice(bytes).map(Self).map_err(|_| Error::Signing)
    }
}

impl Signer for SoftwareKey {
    fn public_key(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.0.verifying_key().to_sec1_point(false).as_bytes())
    }

    fn sign(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        use p256::ecdsa::signature::Signer as _;
        let sig: p256::ecdsa::Signature = self.0.sign(data);
        Ok(sig.to_bytes().to_vec())
    }
}

/// How requests are authenticated.
#[derive(Clone)]
pub enum Auth {
    Session { sid: String, token: String },
    Device { id: String, signer: Arc<dyn Signer> },
    None,
}

/// What an app keeps to connect again.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Saved {
    /// DSM's address, e.g. `https://nas.example.com:5001`.
    pub base: String,
    /// Pinned certificate (SHA-256, hex), if the system does not trust it.
    pub pin: Option<String>,
    /// Paired device id; `None` for DSM account sign-ins.
    pub device: Option<String>,
    /// All addresses in the order they are tried: local network, internet.
    /// Empty: only `base`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addresses: Vec<String>,
    /// More certificates of this NAS.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<String>,
}

/// A connection to the agent on one NAS.
pub struct Client {
    /// With more than one address the others get little time to answer.
    quick: reqwest::Client,
    http: reqwest::Client,
    base: url::Url,
    /// The addresses to try, in order, and the one that worked last.
    addresses: Vec<url::Url>,
    at: std::sync::atomic::AtomicUsize,
    pins: Vec<String>,
    auth: Auth,
    /// DSM's session next to a pairing made while signed in: DSM's own Web
    /// API (the helper's task) needs one. Never saved.
    session: Option<(String, String)>,
    pin: Option<String>,
    verdict: pin::VerdictSlot,
    /// Which of [`ncm_api::PACKAGES`] answered last.
    package: std::sync::atomic::AtomicUsize,
}

/// Answer of the API: status and JSON body.
#[derive(Debug, Clone)]
pub struct Answer {
    pub status: u16,
    pub body: serde_json::Value,
}

fn normalize_base(address: &str) -> Result<url::Url, Error> {
    let text = if address.contains("://") { address.to_string() } else { format!("https://{address}") };
    let mut url = url::Url::parse(&text).map_err(|_| Error::Address)?;
    if url.scheme() != "https" && !(url.scheme() == "http" && url.host_str().is_some_and(is_local_test_host)) {
        return Err(Error::Address);
    }
    url.set_path("");
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

/// Plain HTTP only for local tests (the mock DSM).
fn is_local_test_host(host: &str) -> bool {
    host == "127.0.0.1" || host == "localhost" || host == "[::1]"
}

impl Client {
    /// A client for `base` (DSM's address) with an optional pinned certificate.
    pub fn new(base: &str, pin: Option<String>, auth: Auth) -> Result<Self, Error> {
        Self::with_ways(base, pin, &[], &[], auth)
    }

    /// A client that knows more than one way to the NAS.
    fn with_ways(base: &str, pin: Option<String>, addresses: &[String], pins: &[String], auth: Auth) -> Result<Self, Error> {
        let base = normalize_base(base)?;
        // An address that cannot be used is no reason to give up the others.
        let mut list: Vec<url::Url> = Vec::new();
        for a in addresses.iter().filter_map(|a| normalize_base(a).ok()) {
            if !list.contains(&a) {
                list.push(a);
            }
        }
        if list.is_empty() {
            list.push(base.clone());
        }
        let known: Vec<String> = pin.iter().chain(pins).cloned().collect();
        let (http, quick, verdict) = pin::http_clients(known).map_err(|e| Error::Network(e.to_string()))?;
        Ok(Self {
            quick,
            http,
            base,
            addresses: list,
            at: 0.into(),
            pins: pins.to_vec(),
            auth,
            session: None,
            pin,
            verdict,
            package: 0.into(),
        })
    }

    pub fn saved(&self) -> Saved {
        let text = |u: &url::Url| u.as_str().trim_end_matches('/').to_string();
        Saved {
            base: text(&self.base),
            pin: self.pin.clone(),
            device: match &self.auth {
                Auth::Device { id, .. } => Some(id.clone()),
                _ => None,
            },
            addresses: if self.addresses.len() == 1 && self.addresses[0] == self.base {
                Vec::new()
            } else {
                self.addresses.iter().map(text).collect()
            },
            pins: self.pins.clone(),
        }
    }

    /// Asks the NAS how it is reached now and answers with a client that
    /// knows: the local network first, then the internet. `None` if nothing
    /// is new (or the manager there is older than 0.6.12).
    pub async fn learn(&self) -> Result<Option<Self>, Error> {
        let ways: ncm_api::ConnectionInfo = match self.json("GET", ncm_api::paths::CONNECTION, None).await {
            Err(Error::Api { status: 404, .. }) => return Ok(None),
            other => other?,
        };
        let mut addresses = ways.local;
        let base = self.base.as_str().trim_end_matches('/').to_string();
        // The address someone typed stays a way, before the internet one.
        if !addresses.contains(&base) && ways.internet.as_ref() != Some(&base) {
            addresses.push(base.clone());
        }
        addresses.extend(ways.internet);
        let pins: Vec<String> = ways.pins.into_iter().filter(|p| self.pin.as_ref() != Some(p)).collect();
        // Without an answer about certificates the known ones stay.
        let pins = if pins.is_empty() { self.pins.clone() } else { pins };
        let mut new = Self::with_ways(&base, self.pin.clone(), &addresses, &pins, self.auth.clone())?;
        new.session.clone_from(&self.session);
        Ok((new.saved() != self.saved()).then_some(new))
    }

    /// Sends what `build` makes for an address: first where it worked last,
    /// then the others in order. Only a connection that never came about
    /// moves on, so nothing is ever sent twice.
    async fn send(
        &self,
        build: impl Fn(&reqwest::Client, &str) -> Result<reqwest::RequestBuilder, Error>,
    ) -> Result<reqwest::Response, Error> {
        use std::sync::atomic::Ordering;
        let last = self.at.load(Ordering::Relaxed).min(self.addresses.len() - 1);
        let order: Vec<usize> = std::iter::once(last).chain((0..self.addresses.len()).filter(|i| *i != last)).collect();
        let mut failed = Error::Address;
        for (n, i) in order.iter().enumerate() {
            let http = if n + 1 < order.len() { &self.quick } else { &self.http };
            if let Ok(mut v) = self.verdict.lock() {
                *v = None;
            }
            match build(http, self.addresses[*i].as_str().trim_end_matches('/'))?.send().await {
                Ok(r) => {
                    self.at.store(*i, Ordering::Relaxed);
                    return Ok(r);
                }
                Err(e) => {
                    let never = e.is_connect();
                    failed = self.network_error(&e);
                    if !never {
                        break;
                    }
                }
            }
        }
        Err(failed)
    }

    fn network_error(&self, e: &reqwest::Error) -> Error {
        match self.verdict.lock().ok().and_then(|v| v.clone()) {
            Some(pin::Verdict::Unknown { fingerprint }) => Error::UnknownCertificate(fingerprint),
            Some(pin::Verdict::Changed { fingerprint }) => Error::CertificateChanged(fingerprint),
            _ => Error::Network(e.to_string()),
        }
    }

    /// Signs in with a DSM account (administrators only can use the manager).
    pub async fn sign_in(base: &str, pin: Option<String>, user: &str, password: &str, otp: Option<&str>) -> Result<Self, Error> {
        let mut client = Self::new(base, pin, Auth::None)?;
        let mut form = vec![
            ("api", "SYNO.API.Auth"),
            ("version", "6"),
            ("method", "login"),
            ("session", "NCManager"),
            ("format", "sid"),
            ("enable_syno_token", "yes"),
            ("account", user),
            ("passwd", password),
        ];
        if let Some(code) = otp.filter(|c| !c.is_empty()) {
            form.push(("otp_code", code));
        }
        let res = client.send(|http, base| Ok(http.post(format!("{base}/webapi/entry.cgi")).form(&form))).await?;
        let json: serde_json::Value = res.json().await.map_err(|e| Error::Protocol(e.to_string()))?;
        if json.get("success").and_then(serde_json::Value::as_bool) != Some(true) {
            let code = json.pointer("/error/code").and_then(serde_json::Value::as_u64).unwrap_or(0);
            return Err(if code == 403 { Error::CodeNeeded } else { Error::SignIn(code) });
        }
        let sid = json.pointer("/data/sid").and_then(serde_json::Value::as_str).ok_or_else(|| Error::Protocol("sid".into()))?;
        let token = json.pointer("/data/synotoken").and_then(serde_json::Value::as_str).unwrap_or_default();
        client.auth = Auth::Session { sid: sid.into(), token: token.into() };
        Ok(client)
    }

    /// Pairs a device with the content of the QR code (or the pasted JSON).
    pub async fn pair(payload: &str, name: &str, signer: Arc<dyn Signer>) -> Result<(Self, PairAnswer), Error> {
        let p: PairingPayload = serde_json::from_str(payload.trim()).map_err(|_| Error::PairingText)?;
        let api = url::Url::parse(&p.url).map_err(|_| Error::Address)?;
        let base = format!("{}://{}", api.scheme(), api.host_str().ok_or(Error::Address)?)
            + &api.port().map(|port| format!(":{port}")).unwrap_or_default();
        let pin = (!p.pin.is_empty()).then(|| p.pin.clone());
        Self::with_ways(&base, pin, &p.addresses, &p.pins, Auth::None)?.redeem(&p.code, name, signer).await
    }

    /// Pairs a device with the short code alone. It says neither where the
    /// NAS is nor which certificate it has: `base` is typed, and a
    /// certificate the system does not know has to be confirmed (`pin`).
    pub async fn pair_with_code(
        base: &str,
        pin: Option<String>,
        code: &str,
        name: &str,
        signer: Arc<dyn Signer>,
    ) -> Result<(Self, PairAnswer), Error> {
        let code: String = code.split_whitespace().collect();
        Self::new(base, pin, Auth::None)?.redeem(&code, name, signer).await
    }

    /// Trades a pairing code for a pairing of `signer`'s key.
    async fn redeem(mut self, code: &str, name: &str, signer: Arc<dyn Signer>) -> Result<(Self, PairAnswer), Error> {
        let request = PairRequest { code: code.into(), name: name.into(), public_key: signer.public_key(), purpose: None };
        let body = serde_json::to_value(&request).map_err(|e| Error::Protocol(e.to_string()))?;
        let paired: PairAnswer = self.json("POST", ncm_api::paths::PAIR, Some(body)).await?;
        self.auth = Auth::Device { id: paired.device_id.clone(), signer };
        Ok((self, paired))
    }

    /// Pairs this device with a code it asked for while signed in, over the
    /// address and certificate in use. The sign-in stays for DSM's Web API.
    pub async fn pair_here(&self, code: &str, name: &str, signer: Arc<dyn Signer>) -> Result<(Self, PairAnswer), Error> {
        let s = self.saved();
        let mut client = Self::with_ways(&s.base, s.pin, &s.addresses, &s.pins, Auth::None)?;
        client.session = self.dsm_session().map(|(sid, token)| (sid.to_string(), token.to_string()));
        client.redeem(code, name, signer).await
    }

    /// Pairs this device right after signing in: confirms the password once,
    /// asks for a code and redeems it.
    pub async fn enroll(
        &self,
        password: &str,
        otp: Option<&str>,
        name: &str,
        signer: Arc<dyn Signer>,
    ) -> Result<(Self, PairAnswer), Error> {
        let confirm = ncm_api::StepUpRequest { password: password.into(), otp: otp.filter(|c| !c.is_empty()).map(str::to_string) };
        let body = serde_json::to_value(&confirm).map_err(|e| Error::Protocol(e.to_string()))?;
        let _: ncm_api::StepUpAnswer = self.json("POST", "/api/v1/auth/step-up", Some(body)).await?;
        let offer: ncm_api::PairingOffer = self.json("POST", "/api/v1/devices/pairing", None).await?;
        self.pair_here(&offer.code, name, signer).await
    }

    /// Gives up this device's own pairing on the NAS.
    pub async fn unpair(&self) -> Result<(), Error> {
        let Auth::Device { id, .. } = &self.auth else { return Ok(()) };
        self.json::<serde_json::Value>("DELETE", &format!("/api/v1/devices/{id}"), None).await.map(|_| ())
    }

    fn dsm_session(&self) -> Option<(&str, &str)> {
        match &self.auth {
            Auth::Session { sid, token } => Some((sid, token)),
            _ => self.session.as_ref().map(|(sid, token)| (sid.as_str(), token.as_str())),
        }
    }

    /// A paired device connecting again.
    pub fn device(saved: &Saved, signer: Arc<dyn Signer>) -> Result<Self, Error> {
        let id = saved.device.clone().ok_or(Error::Address)?;
        Self::with_ways(&saved.base, saved.pin.clone(), &saved.addresses, &saved.pins, Auth::Device { id, signer })
    }

    /// Calls the API; the gateway's status header wins over the HTTP status.
    pub async fn call(&self, method: &str, path: &str, body: Option<serde_json::Value>) -> Result<Answer, Error> {
        if !path.starts_with("/api/v1/") {
            return Err(Error::Address);
        }
        let bytes = body.as_ref().map(|b| serde_json::to_vec(b).unwrap_or_default()).unwrap_or_default();
        let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|_| Error::Address)?;
        let build = |http: &reqwest::Client, base: &str, gateway: &str| {
            let mut req = http.request(m.clone(), format!("{base}{gateway}{path}")).header(headers::CLIENT, "app");
            if body.is_some() {
                req = req.header("Content-Type", "application/json").body(bytes.clone());
            }
            match &self.auth {
                Auth::Session { sid, token } => {
                    req = req.header("Cookie", format!("id={sid}")).header("X-SYNO-TOKEN", token);
                }
                Auth::Device { id, signer } => {
                    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    let nonce = random_nonce();
                    // Path with query, exactly as sent.
                    let text = ncm_api::canonical_request(method, path, time, &nonce, &hex::encode(Sha256::digest(&bytes)));
                    let signature = URL_SAFE_NO_PAD.encode(signer.sign(text.as_bytes())?);
                    req = req
                        .header(headers::DEVICE, id)
                        .header(headers::TIME, time.to_string())
                        .header(headers::NONCE, nonce)
                        .header(headers::SIGNATURE, signature);
                }
                Auth::None => {}
            }
            Ok(req)
        };
        // The manager is one of two packages. DSM itself refuses the address
        // of the other one, so no agent has seen that request.
        let first = self.package.load(std::sync::atomic::Ordering::Relaxed);
        let mut answered = None;
        for i in (first..ncm_api::PACKAGES.len()).chain(0..first) {
            let gateway = ncm_api::gateway(ncm_api::PACKAGES[i]);
            let res = self.send(|http, base| build(http, base, &gateway)).await?;
            if res.headers().contains_key("x-ncm-status") {
                self.package.store(i, std::sync::atomic::Ordering::Relaxed);
                answered = Some(res);
                break;
            }
            answered.get_or_insert(res);
        }
        let res = answered.ok_or(Error::Address)?;
        let status = res
            .headers()
            .get("x-ncm-status")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| res.status().as_u16());
        let content_type = res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        let raw = res.bytes().await.map_err(|e| Error::Network(e.to_string()))?;
        let body = if content_type.contains("json") || raw.first() == Some(&b'{') || raw.first() == Some(&b'[') {
            serde_json::from_slice(&raw).unwrap_or(serde_json::Value::Null)
        } else {
            serde_json::Value::String(URL_SAFE_NO_PAD.encode(&raw))
        };
        Ok(Answer { status, body })
    }

    /// Like [`Client::call`], but an error status becomes [`Error::Api`].
    pub async fn json<T: serde::de::DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<T, Error> {
        let answer = self.call(method, path, body).await?;
        if !(200..300).contains(&answer.status) {
            return Err(api_error(answer));
        }
        serde_json::from_value(answer.body).map_err(|e| Error::Protocol(e.to_string()))
    }

    /// Downloads a file (e.g. a diagnostic report).
    pub async fn download(&self, path: &str) -> Result<Vec<u8>, Error> {
        let answer = self.call("GET", path, None).await?;
        if !(200..300).contains(&answer.status) {
            return Err(api_error(answer));
        }
        let text = answer.body.as_str().ok_or_else(|| Error::Protocol("binary".into()))?;
        URL_SAFE_NO_PAD.decode(text).map_err(|e| Error::Protocol(e.to_string()))
    }

    pub async fn info(&self) -> Result<ncm_api::Info, Error> {
        self.json("GET", ncm_api::paths::INFO, None).await
    }

    pub async fn instances(&self) -> Result<Vec<ncm_api::InstanceSummary>, Error> {
        self.json("GET", ncm_api::paths::INSTANCES, None).await
    }

    /// Calls DSM's own Web API with the signed-in session (DSM accounts only).
    async fn webapi(&self, params: &[(&str, String)]) -> Result<serde_json::Value, Error> {
        let Some((sid, token)) = self.dsm_session() else { return Err(Error::SignIn(0)) };
        let res = self
            .send(|http, base| {
                Ok(http
                    .post(format!("{base}/webapi/entry.cgi"))
                    .header("Cookie", format!("id={sid}"))
                    .header("X-SYNO-TOKEN", token)
                    .form(params))
            })
            .await?;
        res.json().await.map_err(|e| Error::Protocol(e.to_string()))
    }

    /// Creates the DSM task of the root helper, like the DSM window does.
    /// DSM asks for the password again for tasks that run as root.
    pub async fn create_helper_task(&self, task: &ncm_api::HelperTask, password: &str, otp: Option<&str>) -> Result<(), Error> {
        let q = |v: &str| serde_json::to_string(v).unwrap_or_default();
        let mut confirm = vec![
            ("api", "SYNO.Core.User.PasswordConfirm".to_string()),
            ("method", "auth".into()),
            ("version", "2".into()),
            ("password", q(password)),
        ];
        if let Some(code) = otp.filter(|c| !c.is_empty()) {
            confirm.push(("otp_code", q(code)));
        }
        let c = self.webapi(&confirm).await?;
        let token = c.pointer("/data/SynoConfirmPWToken").and_then(serde_json::Value::as_str).ok_or(Error::SignIn(400))?.to_string();
        let name = q(&task.task_name);
        let common = |extra: Vec<(&'static str, String)>| {
            let mut v = vec![
                ("task_name", name.clone()),
                ("owner", "{\"0\":\"root\"}".to_string()),
                ("event", q("bootup")),
                ("enable", "true".into()),
                ("depend_on_task", q("")),
                ("notify_enable", "false".into()),
                ("notify_mail", q("")),
                ("notify_if_error", "false".into()),
                ("operation_type", q("script")),
                ("SynoConfirmPWToken", q(&token)),
            ];
            v.extend(extra);
            v
        };
        let existing = self
            .webapi(&[
                ("api", "SYNO.Core.EventScheduler".into()),
                ("method", "get".into()),
                ("version", "1".into()),
                ("task_name", name.clone()),
            ])
            .await?;
        let exists = existing.pointer("/data/task_name").and_then(serde_json::Value::as_str) == Some(task.task_name.as_str());
        if !exists {
            let mut p = common(vec![("operation", q("exit 0"))]);
            p.extend([("api", "SYNO.Core.EventScheduler.Root".into()), ("method", "create".into()), ("version", "1".into())]);
            let r = self.webapi(&p).await?;
            if r.get("success").and_then(serde_json::Value::as_bool) != Some(true) {
                return Err(Error::Api { status: 500, code: "helper-create".into(), message: "error-helper".into() });
            }
        }
        let mut p = common(vec![("old_task_name", name.clone()), ("operation", q(&task.script))]);
        p.extend([("api", "SYNO.Core.EventScheduler.Root".into()), ("method", "set".into()), ("version", "1".into())]);
        let r = self.webapi(&p).await?;
        if r.get("success").and_then(serde_json::Value::as_bool) != Some(true) {
            return Err(Error::Api { status: 500, code: "helper-create".into(), message: "error-helper".into() });
        }
        if exists {
            let _ = self.call("POST", "/api/v1/helper/restart", None).await;
        }
        for _ in 0..12 {
            let _ = self
                .webapi(&[
                    ("api", "SYNO.Core.EventScheduler".into()),
                    ("method", "run".into()),
                    ("version", "1".into()),
                    ("task_name", name.clone()),
                ])
                .await;
            tokio_sleep(5).await;
            if let Ok(status) = self.json::<ncm_api::HelperStatus>("GET", ncm_api::paths::HELPER, None).await
                && status.state == ncm_api::HelperState::Ready
            {
                return Ok(());
            }
        }
        Ok(())
    }
}

async fn tokio_sleep(seconds: u64) {
    tokio::time::sleep(std::time::Duration::from_secs(seconds)).await;
}

fn api_error(answer: Answer) -> Error {
    let code = answer.body.get("code").and_then(serde_json::Value::as_str).unwrap_or("generic").to_string();
    let message = answer.body.get("message").and_then(serde_json::Value::as_str).unwrap_or("error-generic").to_string();
    Error::Api { status: answer.status, code, message }
}

/// A new P-256 key from the system's random source.
pub fn random_signing_key() -> p256::ecdsa::SigningKey {
    use rand_core::RngCore;
    loop {
        let mut bytes = [0u8; 32];
        rand_core::OsRng.fill_bytes(&mut bytes);
        if let Ok(key) = p256::ecdsa::SigningKey::from_slice(&bytes) {
            return key;
        }
    }
}

fn random_nonce() -> String {
    use rand_core::RngCore;
    let mut b = [0u8; 18];
    rand_core::OsRng.fill_bytes(&mut b);
    URL_SAFE_NO_PAD.encode(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(normalize_base("nas.example.com:5001").unwrap().as_str(), "https://nas.example.com:5001/");
        assert!(normalize_base("http://nas.example.com").is_err());
        assert!(normalize_base("http://127.0.0.1:8080").is_ok());
        assert!(normalize_base("ftp://x").is_err());
    }

    #[test]
    fn software_keys_round_trip() {
        let k = SoftwareKey::generate();
        let again = SoftwareKey::from_bytes(&k.to_bytes()).unwrap();
        assert_eq!(k.public_key(), again.public_key());
        assert_eq!(k.sign(b"x").unwrap().len(), 64);
    }
}
