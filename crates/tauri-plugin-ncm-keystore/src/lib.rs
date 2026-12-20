//! The device key of Manager for Nextcloud in the Android Keystore, and the
//! messages on the device.
//!
//! The key (ECDSA P-256) is created inside the Keystore and cannot be
//! exported; the app only asks for the public key and for signatures.
//! On other platforms the plugin does nothing (the desktop app keeps its
//! key in the system keychain).

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime};

#[cfg(target_os = "android")]
use tauri::plugin::PluginHandle;

/// Public key as X.509 SubjectPublicKeyInfo (DER, base64).
#[derive(Debug, Deserialize)]
pub struct PublicKey {
    pub spki: String,
}

/// Signature as DER (base64).
#[derive(Debug, Deserialize)]
pub struct Signature {
    pub der: String,
}

#[derive(Debug, Serialize)]
struct SignArgs<'a> {
    data: &'a str,
}

/// Whether messages can be shown and are switched on here.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct PushState {
    /// Google's services are there to wake the app.
    pub available: bool,
    pub active: bool,
    /// Android lets the app show messages.
    pub allowed: bool,
}

#[derive(Debug, Deserialize)]
struct Token {
    token: String,
}

/// What the device needs to fetch messages while the app is closed.
#[derive(Debug, Serialize)]
pub struct PushSetup {
    pub device: String,
    pub addresses: Vec<String>,
    pub pins: Vec<String>,
    /// Newest message that is no news; `None` keeps what the device knows.
    pub after: Option<u64>,
}

/// Access to the key in the Keystore.
pub struct Keystore<R: Runtime> {
    #[cfg(target_os = "android")]
    handle: PluginHandle<R>,
    #[cfg(not(target_os = "android"))]
    _marker: std::marker::PhantomData<fn() -> R>,
}

impl<R: Runtime> Keystore<R> {
    /// Runs a command of the Android side; there is none elsewhere.
    fn run<T: serde::de::DeserializeOwned>(&self, command: &str, args: impl Serialize) -> Result<T, String> {
        #[cfg(target_os = "android")]
        {
            self.handle.run_mobile_plugin(command, args).map_err(|e| match e {
                tauri::plugin::mobile::PluginInvokeError::InvokeRejected(r) => r.message.unwrap_or_default(),
                other => other.to_string(),
            })
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (command, serde_json::to_value(args));
            Err("keystore-android-only".into())
        }
    }

    pub fn push_state(&self) -> PushState {
        self.run("pushState", ()).unwrap_or_default()
    }

    /// Subscribes to the key of a NAS; answers the token it sends to. With
    /// `ask` Android asks the user whether the app may show messages; with
    /// `fresh` the sign-up there is gets replaced.
    pub fn push_subscribe(&self, key: &str, ask: bool, fresh: bool) -> Result<String, String> {
        self.run::<Token>("pushSubscribe", serde_json::json!({ "key": key, "ask": ask, "fresh": fresh })).map(|t| t.token)
    }

    pub fn push_configure(&self, setup: &PushSetup) -> Result<(), String> {
        self.run::<serde_json::Value>("pushConfigure", setup).map(|_| ())
    }

    pub fn push_off(&self) -> Result<(), String> {
        self.run::<serde_json::Value>("pushOff", ()).map(|_| ())
    }

    /// Creates the key if there is none; answers the public key.
    pub fn public_key(&self) -> Result<PublicKey, String> {
        #[cfg(target_os = "android")]
        {
            self.handle.run_mobile_plugin("publicKey", ()).map_err(|e| e.to_string())
        }
        #[cfg(not(target_os = "android"))]
        {
            Err("keystore-android-only".into())
        }
    }

    /// Signs `data` (base64) with SHA256withECDSA.
    pub fn sign(&self, data_b64: &str) -> Result<Signature, String> {
        #[cfg(target_os = "android")]
        {
            self.handle.run_mobile_plugin("sign", SignArgs { data: data_b64 }).map_err(|e| e.to_string())
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = SignArgs { data: data_b64 };
            Err("keystore-android-only".into())
        }
    }

    /// Deletes the key (when the device is unpaired).
    pub fn delete(&self) -> Result<(), String> {
        #[cfg(target_os = "android")]
        {
            self.handle.run_mobile_plugin::<serde_json::Value>("delete", ()).map(|_| ()).map_err(|e| e.to_string())
        }
        #[cfg(not(target_os = "android"))]
        {
            Ok(())
        }
    }
}

/// Access from the app: `app.ncm_keystore()`.
pub trait KeystoreExt<R: Runtime> {
    fn ncm_keystore(&self) -> &Keystore<R>;
}

impl<R: Runtime, T: Manager<R>> KeystoreExt<R> for T {
    fn ncm_keystore(&self) -> &Keystore<R> {
        self.state::<Keystore<R>>().inner()
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("ncm-keystore")
        .setup(|app, _api| {
            #[cfg(target_os = "android")]
            let keystore =
                Keystore { handle: _api.register_android_plugin("io.github.soulinfernode.ncmanager.keystore", "KeystorePlugin")? };
            #[cfg(not(target_os = "android"))]
            let keystore: Keystore<R> = Keystore { _marker: std::marker::PhantomData };
            app.manage(keystore);
            Ok(())
        })
        .build()
}
