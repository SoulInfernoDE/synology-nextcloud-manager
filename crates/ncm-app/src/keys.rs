//! The device key: on Android inside the Android Keystore (never exported),
//! on desktops in the system keychain (Secret Service, macOS Keychain,
//! Windows Credential Manager).

use std::sync::Arc;

use ncm_client::Signer;
use tauri::AppHandle;

#[cfg(not(target_os = "android"))]
const SERVICE: &str = "Manager for Nextcloud";
#[cfg(not(target_os = "android"))]
const ACCOUNT: &str = "device-key";

#[cfg(not(target_os = "android"))]
pub fn signer(_app: &AppHandle) -> Result<Arc<dyn Signer>, String> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| e.to_string())?;
    let key = match entry.get_password() {
        Ok(hex_key) => {
            let bytes: Vec<u8> =
                (0..hex_key.len()).step_by(2).filter_map(|i| u8::from_str_radix(hex_key.get(i..i + 2)?, 16).ok()).collect();
            ncm_client::SoftwareKey::from_bytes(&bytes).map_err(|e| e.to_string())?
        }
        Err(_) => {
            let key = ncm_client::SoftwareKey::generate();
            let hex_key: String = key.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
            entry.set_password(&hex_key).map_err(|e| e.to_string())?;
            key
        }
    };
    Ok(Arc::new(key))
}

#[cfg(not(target_os = "android"))]
pub fn forget(_app: &AppHandle) {
    if let Ok(entry) = keyring::Entry::new(SERVICE, ACCOUNT) {
        let _ = entry.delete_credential();
    }
}

#[cfg(target_os = "android")]
pub fn signer(app: &AppHandle) -> Result<Arc<dyn Signer>, String> {
    use tauri_plugin_ncm_keystore::KeystoreExt;
    let spki = app.ncm_keystore().public_key()?.spki;
    Ok(Arc::new(AndroidSigner { app: app.clone(), spki }))
}

#[cfg(target_os = "android")]
pub fn forget(app: &AppHandle) {
    use tauri_plugin_ncm_keystore::KeystoreExt;
    let _ = app.ncm_keystore().delete();
}

#[cfg(target_os = "android")]
struct AndroidSigner {
    app: AppHandle,
    spki: String,
}

#[cfg(target_os = "android")]
impl Signer for AndroidSigner {
    fn public_key(&self) -> String {
        use base64::Engine;
        use p256::pkcs8::DecodePublicKey;
        let der = base64::engine::general_purpose::STANDARD.decode(&self.spki).unwrap_or_default();
        p256::PublicKey::from_public_key_der(&der)
            .map(|k| {
                base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(p256::ecdsa::VerifyingKey::from(&k).to_sec1_point(false).as_bytes())
            })
            .unwrap_or_default()
    }

    fn sign(&self, data: &[u8]) -> Result<Vec<u8>, ncm_client::Error> {
        use base64::Engine;
        use tauri_plugin_ncm_keystore::KeystoreExt;
        let input = base64::engine::general_purpose::STANDARD.encode(data);
        let der = self.app.ncm_keystore().sign(&input).map_err(|_| ncm_client::Error::Signing)?.der;
        let bytes = base64::engine::general_purpose::STANDARD.decode(der).map_err(|_| ncm_client::Error::Signing)?;
        let sig = p256::ecdsa::Signature::from_der(&bytes).map_err(|_| ncm_client::Error::Signing)?;
        Ok(sig.to_bytes().to_vec())
    }
}
