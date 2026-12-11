//! The saved connection: address, pinned certificate and device id. No
//! password and no key is in this file.

use ncm_client::Saved;
use tauri::{AppHandle, Manager};

fn path(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("connection.json"))
}

pub fn load(app: &AppHandle) -> Option<Saved> {
    serde_json::from_slice(&std::fs::read(path(app)?).ok()?).ok()
}

pub fn store(app: &AppHandle, saved: &Saved) -> std::io::Result<()> {
    let p = path(app).ok_or_else(|| std::io::Error::other("no config folder"))?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(p, serde_json::to_vec_pretty(saved).unwrap_or_default())
}

pub fn forget(app: &AppHandle) {
    if let Some(p) = path(app) {
        let _ = std::fs::remove_file(p);
    }
}
