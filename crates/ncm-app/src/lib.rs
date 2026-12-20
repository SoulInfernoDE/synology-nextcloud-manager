//! Manager for Nextcloud as an app: the same interface as the DSM window,
//! talking to the agent on the NAS through the client crate. The interface
//! calls one command, `api`, for every API request; connecting and the
//! device key are handled here.

#![forbid(unsafe_code)]

mod appearance;
mod keys;
mod messages;
mod saved;

use std::sync::Arc;

use base64::Engine;
use ncm_client::{Client, Saved, Signer};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tokio::sync::RwLock;

/// The current connection.
#[derive(Default)]
pub struct Connection(RwLock<Option<Client>>);

#[derive(Debug, Clone, Serialize)]
struct ConnectionInfo {
    url: String,
    mode: &'static str,
    name: String,
    /// Id of this device's pairing.
    device: Option<String>,
    /// Signed in, but the pairing asked for did not work: the text to show.
    not_paired: Option<String>,
}

#[derive(Debug, Serialize)]
struct RawAnswer {
    status: u16,
    body: serde_json::Value,
}

fn info(saved: &Saved) -> ConnectionInfo {
    ConnectionInfo {
        url: saved.base.clone(),
        mode: if saved.device.is_some() { "device" } else { "account" },
        name: saved.base.trim_start_matches("https://").split([':', '/']).next().unwrap_or_default().to_string(),
        device: saved.device.clone(),
        not_paired: None,
    }
}

/// What this device is called on the NAS unless the user says otherwise.
/// Android has no host name worth showing; the page reads the model.
#[tauri::command]
fn device_name() -> String {
    #[cfg(mobile)]
    return String::new();
    #[cfg(not(mobile))]
    gethostname::gethostname().to_string_lossy().split('.').next().unwrap_or_default().to_string()
}

/// A saved paired device connects again at start; DSM account sessions are
/// not kept (the password is never stored).
#[tauri::command]
async fn saved_connection(app: AppHandle, conn: State<'_, Connection>) -> Result<Option<ConnectionInfo>, String> {
    if conn.0.read().await.is_some() {
        return Ok(conn.0.read().await.as_ref().map(|c| info(&c.saved())));
    }
    let Some(saved) = saved::load(&app) else { return Ok(None) };
    if saved.device.is_none() {
        return Ok(None);
    }
    let signer = signer(&app).await.map_err(|e| e.to_string())?;
    let client = Client::device(&saved, signer).map_err(|e| e.key())?;
    *conn.0.write().await = Some(client);
    // Addresses and certificates change: ask once per start, next to the page.
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let conn = handle.state::<Connection>();
        let learned = match conn.0.read().await.as_ref() {
            Some(c) => c.learn().await,
            None => return,
        };
        if let Ok(Some(better)) = learned {
            let mut slot = conn.0.write().await;
            // Still the same pairing, not a new sign-in meanwhile.
            if slot.as_ref().is_some_and(|c| c.saved().device == better.saved().device) {
                let _ = saved::store(&handle, &better.saved());
                *slot = Some(better);
            }
        }
        // With what is known now; asking Google's services takes a moment.
        let known = conn.0.read().await.as_ref().map(Client::saved);
        if let Some(saved) = known {
            messages::renew(&handle, &conn, &saved).await;
        }
    });
    Ok(Some(info(&saved)))
}

/// The certificate the user confirmed for an address before.
fn confirmed(app: &AppHandle, url: &str) -> Option<String> {
    saved::load(app).filter(|s| s.base.trim_end_matches('/') == url.trim_end_matches('/')).and_then(|s| s.pin)
}

/// DSM's own certificate: the page shows its fingerprint and the user
/// confirms it once.
fn ask_certificate(e: &ncm_client::Error) -> String {
    match e {
        ncm_client::Error::UnknownCertificate(fingerprint) => format!("certificate:{fingerprint}"),
        other => other.key(),
    }
}

#[tauri::command]
async fn connect_account(
    app: AppHandle,
    conn: State<'_, Connection>,
    url: String,
    user: String,
    password: String,
    otp: Option<String>,
    pair_as: Option<String>,
) -> Result<ConnectionInfo, String> {
    let client = Client::sign_in(&url, confirmed(&app, &url), &user, &password, otp.as_deref()).await.map_err(|e| ask_certificate(&e))?;
    // A pairing that fails never costs the sign-in: the devices page offers it again.
    let (client, not_paired) = match pair_as {
        None => (client, None),
        Some(name) => match signer(&app).await {
            Err(_) => (client, Some("connect-keychain".to_string())),
            Ok(signer) => match client.enroll(&password, otp.as_deref(), &name, signer).await {
                Ok((paired, _)) => (paired, None),
                Err(e) => (client, Some(e.key())),
            },
        },
    };
    let mut result = keep(&app, &conn, client).await?;
    result.not_paired = not_paired;
    Ok(result)
}

/// The device key. The system's password store waits with an event loop of
/// its own, which must not start inside the one that serves the page: there
/// it stops the request without an answer.
async fn signer(app: &AppHandle) -> Result<Arc<dyn Signer>, String> {
    let app = app.clone();
    let key = tauri::async_runtime::spawn_blocking(move || keys::signer(&app));
    // A locked store asks for its own password: time enough to type it, but
    // an unanswered question must not hold the sign-in up for good.
    match tokio::time::timeout(std::time::Duration::from_secs(60), key).await {
        Ok(done) => done.map_err(|e| e.to_string())?,
        Err(_) => Err("the password store did not answer".into()),
    }
}

/// Remembers the connection and uses it from now on.
async fn keep(app: &AppHandle, conn: &Connection, client: Client) -> Result<ConnectionInfo, String> {
    // Which other ways lead to this NAS; without an answer the one in use.
    let learned = tokio::time::timeout(std::time::Duration::from_secs(20), client.learn()).await;
    let client = if let Ok(Ok(Some(better))) = learned { better } else { client };
    let saved = client.saved();
    saved::store(app, &saved).map_err(|e| e.to_string())?;
    *conn.0.write().await = Some(client);
    Ok(info(&saved))
}

/// Pairs this device while it is signed in, with a code the page asked for.
#[tauri::command]
async fn pair_this_device(app: AppHandle, conn: State<'_, Connection>, code: String, name: String) -> Result<ConnectionInfo, String> {
    let signer = signer(&app).await.map_err(|_| "connect-keychain".to_string())?;
    let client = {
        let guard = conn.0.read().await;
        let client = guard.as_ref().ok_or("error-auth-missing")?;
        client.pair_here(&code, &name, signer).await.map_err(|e| e.key())?.0
    };
    keep(&app, &conn, client).await
}

/// Trusts a certificate fingerprint the user has compared.
#[tauri::command]
async fn trust_certificate(app: AppHandle, url: String, fingerprint: String) -> Result<(), String> {
    if fingerprint.len() != 64 || !fingerprint.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("error-invalid".into());
    }
    saved::store(
        &app,
        &Saved { base: url, pin: Some(fingerprint.to_ascii_lowercase()), device: None, addresses: Vec::new(), pins: Vec::new() },
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn connect_pairing(
    app: AppHandle,
    conn: State<'_, Connection>,
    payload: String,
    name: String,
    url: Option<String>,
) -> Result<ConnectionInfo, String> {
    let signer = signer(&app).await.map_err(|_| "connect-keychain".to_string())?;
    // The whole text knows the way to the NAS, the short code does not.
    let (client, _answer) = match url {
        None => Client::pair(&payload, &name, signer).await.map_err(|e| e.key())?,
        Some(url) => Client::pair_with_code(&url, confirmed(&app, &url), &payload, &name, signer).await.map_err(|e| ask_certificate(&e))?,
    };
    keep(&app, &conn, client).await
}

#[tauri::command]
async fn disconnect(app: AppHandle, conn: State<'_, Connection>) -> Result<(), String> {
    messages::forget(&app);
    // The NAS should not list a device whose key is gone. Without a network
    // the pairing ends there by itself, unused.
    if let Some(client) = conn.0.write().await.take() {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), client.unpair()).await;
    }
    saved::forget(&app);
    let _ = tauri::async_runtime::spawn_blocking(move || keys::forget(&app)).await;
    Ok(())
}

#[tauri::command]
async fn api(conn: State<'_, Connection>, method: String, path: String, body: Option<serde_json::Value>) -> Result<RawAnswer, String> {
    let guard = conn.0.read().await;
    let client = guard.as_ref().ok_or("error-auth-missing")?;
    let answer = client.call(&method, &path, body).await.map_err(|e| e.key())?;
    Ok(RawAnswer { status: answer.status, body: answer.body })
}

#[tauri::command]
async fn download(app: AppHandle, conn: State<'_, Connection>, path: String, file_name: String) -> Result<(), String> {
    use tauri_plugin_dialog::DialogExt;
    let bytes = {
        let guard = conn.0.read().await;
        let client = guard.as_ref().ok_or("error-auth-missing")?;
        client.download(&path).await.map_err(|e| e.key())?
    };
    let Some(target) = app.dialog().file().set_file_name(&file_name).blocking_save_file() else { return Ok(()) };
    let path = target.into_path().map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

#[tauri::command]
async fn create_helper_task(
    conn: State<'_, Connection>,
    task: ncm_api::HelperTask,
    password: String,
    otp: Option<String>,
) -> Result<(), String> {
    let guard = conn.0.read().await;
    let client = guard.as_ref().ok_or("error-auth-missing")?;
    client.create_helper_task(&task, &password, otp.as_deref()).await.map_err(|e| e.key())
}

/// For the "copy the public key" display in the app (not used for signing).
#[allow(dead_code)]
fn public_key_preview(signer: &Arc<dyn Signer>) -> String {
    let key = signer.public_key();
    base64::engine::general_purpose::STANDARD.encode(&key.as_bytes()[..key.len().min(12)])
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(appearance::plugin())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_ncm_keystore::init())
        .manage(Connection::default())
        .setup(|app| {
            let _ = app.path().app_config_dir();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            saved_connection,
            device_name,
            pair_this_device,
            messages::message_state,
            messages::messages_on,
            messages::messages_off,
            messages::messages_test,
            connect_account,
            trust_certificate,
            connect_pairing,
            disconnect,
            api,
            download,
            create_helper_task
        ])
        .run(tauri::generate_context!())
        .expect("error while running the app");
}
