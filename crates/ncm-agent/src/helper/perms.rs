//! Permissions in the webroot and `@eaDir` folders.
//!
//! Hardened: webroot `root:http` 750, files 640; `apps`, `config`, `themes`
//! and `updater` belong to `http` (Nextcloud writes there); `config.php`
//! 640; `occ` 740. The updater mode gives everything to `http` (750/640),
//! which is enough for Nextcloud's updater, never 777.
//! Symbolic links are never followed; the data folder is left alone.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use ncm_core::protocol::PermissionMode;

use super::sys;

fn chown(path: &Path, uid: u32, gid: u32) -> Result<(), String> {
    rustix::fs::chownat(
        rustix::fs::CWD,
        path,
        Some(rustix::fs::Uid::from_raw(uid)),
        Some(rustix::fs::Gid::from_raw(gid)),
        rustix::fs::AtFlags::SYMLINK_NOFOLLOW,
    )
    .map_err(|e| format!("chown {}: {e}", path.display()))
}

fn chmod(path: &Path, mode: u32) -> Result<(), String> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).map_err(|e| format!("chmod {}: {e}", path.display()))
}

/// Applies a mode below `webroot`, skipping `data` (or the data folder).
pub fn apply(webroot: &str, data: Option<&str>, mode: PermissionMode) -> Result<u64, String> {
    let root = std::fs::canonicalize(webroot).map_err(|e| e.to_string())?;
    if !ncm_core::validate::valid_volume_path(&root.to_string_lossy()) || !root.join("occ").is_file() {
        return Err("path-refused".into());
    }
    let (http_uid, http_gid) = sys::user("http").ok_or("no http user")?;
    let data_real = data.and_then(|d| std::fs::canonicalize(d).ok());
    let writable = ["apps", "config", "themes", "updater", "apps-extra", "custom_apps"];
    let mut changed = 0u64;
    let mut stack = vec![(root.clone(), false)];
    while let Some((dir, http_owned)) = stack.pop() {
        let owner = if http_owned || mode == PermissionMode::Updater { http_uid } else { 0 };
        chown(&dir, owner, http_gid)?;
        chmod(&dir, 0o750)?;
        changed += 1;
        let entries = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
        for e in entries.filter_map(Result::ok) {
            let path = e.path();
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() {
                continue;
            }
            if data_real.as_ref().is_some_and(|d| &path == d) || (dir == root && e.file_name() == "data") {
                continue;
            }
            let child_http = http_owned || (dir == root && writable.iter().any(|w| e.file_name() == *w));
            if t.is_dir() {
                if e.file_name() == "@eaDir" {
                    continue;
                }
                stack.push((path, child_http));
            } else if t.is_file() {
                let file_owner = if child_http || mode == PermissionMode::Updater { http_uid } else { 0 };
                let file_mode = if dir == root && e.file_name() == "occ" { 0o740 } else { 0o640 };
                chown(&path, file_owner, http_gid)?;
                chmod(&path, file_mode)?;
                changed += 1;
            }
        }
    }
    // Files Nextcloud changes itself.
    for name in [".htaccess", ".user.ini"] {
        let p = root.join(name);
        if p.is_file() {
            chown(&p, http_uid, http_gid)?;
            chmod(&p, if name == ".htaccess" { 0o644 } else { 0o640 })?;
        }
    }
    Ok(changed)
}

/// Removes `@eaDir` folders below the webroot (not in the data folder).
pub fn remove_eadir(webroot: &str) -> Result<u32, String> {
    let root = std::fs::canonicalize(webroot).map_err(|e| e.to_string())?;
    if !ncm_core::validate::valid_volume_path(&root.to_string_lossy()) || !root.join("occ").is_file() {
        return Err("path-refused".into());
    }
    let mut removed = 0;
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.filter_map(Result::ok) {
            let Ok(t) = e.file_type() else { continue };
            if !t.is_dir() || t.is_symlink() {
                continue;
            }
            if e.file_name() == "@eaDir" {
                std::fs::remove_dir_all(e.path()).map_err(|x| x.to_string())?;
                removed += 1;
            } else if !(dir == root && e.file_name() == "data") {
                stack.push(e.path());
            }
        }
    }
    Ok(removed)
}
