//! Messages of the manager on this device (Android): the NAS nudges the
//! device through Google's push service without saying why, and the device
//! asks the NAS over the pairing what is new. The asking is done by the
//! Android side of the keystore plugin, so it works while the app is closed.

use ncm_api::{PushInfo, PushRequest, paths};
use ncm_client::{Client, Saved};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_ncm_keystore::{KeystoreExt, PushSetup, PushState};

use crate::Connection;

/// Switching on, switching off and renewing take turns: a renewal that is
/// still under way must not switch on again what the user just switched off.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Serialize)]
pub struct MessageState {
    /// This kind of device can show messages at all.
    supported: bool,
    #[serde(flatten)]
    device: PushState,
}

/// Runs a call of the Android side, which may wait for the user, away from
/// the threads that serve the page.
async fn device<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&tauri_plugin_ncm_keystore::Keystore<tauri::Wry>) -> T + Send + 'static,
) -> Result<T, String> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || work(app.ncm_keystore())).await.map_err(|e| e.to_string())
}

/// A text for the page from a reason of the Android side.
fn reason(e: &str) -> String {
    let known = ["push-no-google", "push-not-allowed", "push-no-token"].into_iter().find(|k| e.contains(k));
    format!("error-{}", known.unwrap_or("push-no-token"))
}

async fn ask<T: serde::de::DeserializeOwned>(
    conn: &Connection,
    method: &str,
    path: &str,
    body: Option<serde_json::Value>,
) -> Result<T, String> {
    let guard = conn.0.read().await;
    let client = guard.as_ref().ok_or("error-auth-missing")?;
    client.json(method, path, body).await.map_err(|e| e.key())
}

fn setup(saved: &Saved, after: Option<u64>) -> Option<PushSetup> {
    Some(PushSetup {
        device: saved.device.clone()?,
        addresses: if saved.addresses.is_empty() { vec![saved.base.clone()] } else { saved.addresses.clone() },
        pins: saved.pin.iter().chain(&saved.pins).cloned().collect(),
        after,
    })
}

/// Subscribes and tells the NAS. `ask`: the user switched it on just now.
async fn subscribe(app: &AppHandle, conn: &Connection, saved: &Saved, ask_user: bool) -> Result<(), String> {
    let info: PushInfo = ask(conn, "GET", paths::PUSH, None).await?;
    let token = device(app, move |k| k.push_subscribe(&info.key, ask_user)).await?.map_err(|e| reason(&e))?;
    let body = serde_json::to_value(PushRequest { token }).map_err(|e| e.to_string())?;
    let info: PushInfo = ask(conn, "PUT", paths::PUSH, Some(body)).await?;
    // Switched on now: nothing older is news. Otherwise the device goes on
    // where it was.
    let setup = setup(saved, ask_user.then_some(info.latest)).ok_or("error-push-device-only")?;
    device(app, move |k| k.push_configure(&setup)).await?
}

#[tauri::command]
pub async fn message_state(app: AppHandle) -> Result<MessageState, String> {
    let state = device(&app, |k| k.push_state()).await?;
    Ok(MessageState { supported: cfg!(target_os = "android"), device: state })
}

#[tauri::command]
pub async fn messages_on(app: AppHandle, conn: State<'_, Connection>) -> Result<(), String> {
    let _turn = TURN.lock().await;
    let saved = conn.0.read().await.as_ref().map(Client::saved).ok_or("error-auth-missing")?;
    subscribe(&app, &conn, &saved, true).await
}

#[tauri::command]
pub async fn messages_off(app: AppHandle, conn: State<'_, Connection>) -> Result<(), String> {
    let _turn = TURN.lock().await;
    device(&app, |k| k.push_off()).await??;
    ask::<PushInfo>(&conn, "DELETE", paths::PUSH, None).await.map(|_| ())
}

#[tauri::command]
pub async fn messages_test(conn: State<'_, Connection>) -> Result<(), String> {
    ask::<PushInfo>(&conn, "POST", paths::PUSH_TEST, None).await.map(|_| ())
}

/// Once per start: Google may have given the device a new token, and the
/// NAS may have new addresses or certificates.
pub async fn renew(app: &AppHandle, conn: &Connection, saved: &Saved) {
    let _turn = TURN.lock().await;
    if cfg!(target_os = "android") && device(app, |k| k.push_state()).await.is_ok_and(|s| s.active) {
        let _ = subscribe(app, conn, saved, false).await;
    }
}

/// The pairing ends: this device is not to be woken any more.
pub fn forget(app: &AppHandle) {
    if cfg!(target_os = "android") {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || app.ncm_keystore().push_off());
    }
}
