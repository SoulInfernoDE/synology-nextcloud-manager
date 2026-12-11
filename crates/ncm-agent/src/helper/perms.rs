//! Permissions in the webroot and `@eaDir` folders.
//!
//! Hardened: webroot `root:http` 750, files 640; `apps`, `config`, `themes`
//! and `updater` belong to `http` (Nextcloud writes there); `config.php`
//! 640; `occ` 740. The updater mode gives everything to `http` (750/640),
//! which is enough for Nextcloud's updater, never 777.
//!
//! `http` may change the folders it owns while a walk runs, so every walk
//! holds the folders open and works relative to them: links are never
//! followed, owner and mode are set on opened entries, and regular files
//! with further hard links are left alone. The data folder is left alone.

use std::ffi::OsStr;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::Path;

use ncm_core::protocol::PermissionMode;
use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags};

use super::sys;
use crate::safe_fs::{self, Change, Entry, Kind};

/// Folders below the webroot that Nextcloud writes to.
const WRITABLE: [&str; 6] = ["apps", "config", "themes", "updater", "apps-extra", "custom_apps"];

/// Applies a mode below `webroot`, skipping `data` (or the data folder).
pub fn apply(webroot: &str, data: Option<&str>, mode: PermissionMode) -> Result<u64, String> {
    let root = std::fs::canonicalize(webroot).map_err(|e| e.to_string())?;
    if !ncm_core::validate::valid_volume_path(&root.to_string_lossy()) || !root.join("occ").is_file() {
        return Err("path-refused".into());
    }
    let (http_uid, http_gid) = sys::user("http").ok_or("no http user")?;
    let data_id = data.and_then(|d| rustix::fs::stat(d).ok()).map(|st| safe_fs::file_id(&st));
    let root_fd = safe_fs::open_dir_nofollow(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    apply_tree(root_fd.as_fd(), &root, data_id, mode, (http_uid, http_gid), &mut safe_fs::fchown)
}

/// The walk of [`apply`] on an open webroot; `chown` is injectable for tests.
fn apply_tree(
    root_fd: BorrowedFd<'_>,
    root: &Path,
    data_id: Option<(u64, u64)>,
    mode: PermissionMode,
    (http_uid, http_gid): (u32, u32),
    chown: &mut safe_fs::Chown<'_>,
) -> Result<u64, String> {
    let updater = mode == PermissionMode::Updater;
    let owner = |http_owned: bool| if http_owned || updater { http_uid } else { 0 };
    let root_change = Change { uid: owner(false), gid: http_gid, mode: Some(0o750) };
    let mut decide = |http_owned: &bool, e: &Entry<'_>| {
        let at_root = e.depth == 0;
        if data_id == Some(safe_fs::file_id(e.stat)) || (at_root && e.name == "data") {
            return None;
        }
        let child_http = *http_owned || (at_root && WRITABLE.iter().any(|w| e.name == *w));
        match e.kind {
            Kind::Dir if e.name == "@eaDir" => None,
            Kind::Dir => Some((Change { uid: owner(child_http), gid: http_gid, mode: Some(0o750) }, child_http)),
            Kind::File => {
                let file_mode = if at_root && e.name == "occ" { 0o740 } else { 0o640 };
                Some((Change { uid: owner(child_http), gid: http_gid, mode: Some(file_mode) }, child_http))
            }
        }
    };
    let changed = safe_fs::walk(root_fd, root, root_change, false, &mut decide, chown)?;
    // Files Nextcloud changes itself.
    for name in [".htaccess", ".user.ini"] {
        let change = Change { uid: http_uid, gid: http_gid, mode: Some(if name == ".htaccess" { 0o644 } else { 0o640 }) };
        set_root_file(root_fd, OsStr::new(name), change, chown).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(changed)
}

/// Changes a regular file directly in the open webroot (not a link, not a
/// file with further hard links).
fn set_root_file(root_fd: BorrowedFd<'_>, name: &OsStr, change: Change, chown: &mut safe_fs::Chown<'_>) -> std::io::Result<()> {
    match rustix::fs::statat(root_fd, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) == FileType::RegularFile => {}
        _ => return Ok(()),
    }
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let fd = match rustix::fs::openat(root_fd, name, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT | rustix::io::Errno::LOOP | rustix::io::Errno::NXIO) => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let st = rustix::fs::fstat(&fd)?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile || st.st_nlink > 1 {
        return Ok(());
    }
    chown(fd.as_fd(), change.uid, change.gid)?;
    if let Some(mode) = change.mode {
        rustix::fs::fchmod(&fd, Mode::from_raw_mode(mode))?;
    }
    Ok(())
}

/// Gives a whole tree to `uid:gid` (modes are kept), like `chown -R` but
/// without following links and without touching links or files with
/// further hard links.
pub fn chown_tree(root_fd: BorrowedFd<'_>, root: &Path, uid: u32, gid: u32) -> Result<u64, String> {
    let change = Change { uid, gid, mode: None };
    safe_fs::walk(root_fd, root, change, (), &mut |(), _| Some((change, ())), &mut safe_fs::fchown)
}

/// Removes `@eaDir` folders below the webroot (not in the data folder).
pub fn remove_eadir(webroot: &str) -> Result<u32, String> {
    let root = std::fs::canonicalize(webroot).map_err(|e| e.to_string())?;
    if !ncm_core::validate::valid_volume_path(&root.to_string_lossy()) || !root.join("occ").is_file() {
        return Err("path-refused".into());
    }
    let root_fd = safe_fs::open_dir_nofollow(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    remove_eadir_tree(root_fd.as_fd())
}

fn remove_eadir_tree(root_fd: BorrowedFd<'_>) -> Result<u32, String> {
    let mut removed = 0;
    let mut stack = vec![(Dir::read_from(root_fd).map_err(|e| e.to_string())?, 0usize)];
    while let Some((dir, depth)) = stack.last_mut() {
        let depth = *depth;
        let Some(entry) = dir.read() else {
            stack.pop();
            continue;
        };
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        if name.to_bytes() == b"." || name.to_bytes() == b".." {
            continue;
        }
        let parent = dir.fd().map_err(|e| e.to_string())?;
        let Ok(st) = rustix::fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) else { continue };
        if FileType::from_raw_mode(st.st_mode) != FileType::Directory {
            continue;
        }
        if name.to_bytes() == b"@eaDir" {
            safe_fs::remove_tree_at(parent, name, depth + 1).map_err(|e| e.to_string())?;
            removed += 1;
        } else if !(depth == 0 && name.to_bytes() == b"data") && depth < safe_fs::MAX_DEPTH {
            let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            let Ok(fd) = rustix::fs::openat(parent, name, flags, Mode::empty()) else { continue };
            let Ok(sub) = Dir::new(fd) else { continue };
            stack.push((sub, depth + 1));
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    fn mode_of(p: &Path) -> u32 {
        std::fs::symlink_metadata(p).unwrap().mode() & 0o7777
    }

    fn chmod(p: &Path, mode: u32) {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// A webroot with a link from `apps` to a folder outside (as `http`
    /// could plant it) and a data folder.
    fn webroot() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("etc");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("shadow"), b"x").unwrap();
        chmod(&outside.join("shadow"), 0o604);
        chmod(&outside, 0o755);
        let root = dir.path().join("nextcloud");
        for d in ["apps/foo", "config", "lib", "data/admin", "@eaDir/x", "lib/@eaDir"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        for f in ["occ", "index.php", "config/config.php", "apps/foo/app.php", "data/admin/file", ".htaccess"] {
            std::fs::write(root.join(f), b"x").unwrap();
        }
        std::os::unix::fs::symlink(&outside, root.join("apps/evil")).unwrap();
        std::os::unix::fs::symlink(outside.join("shadow"), root.join(".user.ini")).unwrap();
        std::fs::hard_link(outside.join("shadow"), root.join("apps/twin")).unwrap();
        (dir, root, outside)
    }

    #[test]
    fn apply_sets_modes_and_owners_without_following_links() {
        let (_dir, root, outside) = webroot();
        chmod(&root.join("data/admin/file"), 0o666);
        let mut owners: Vec<((u64, u64), u32)> = Vec::new();
        let mut chown = |fd: BorrowedFd<'_>, uid: u32, _: u32| {
            let st = rustix::fs::fstat(fd)?;
            owners.push((safe_fs::file_id(&st), uid));
            Ok(())
        };
        let fd = safe_fs::open_dir_nofollow(&root).unwrap();
        let n = apply_tree(fd.as_fd(), &root, None, PermissionMode::Hardened, (33, 33), &mut chown).unwrap();
        // Folders: root, apps, apps/foo, config, lib. Files: occ, index.php,
        // config.php, app.php, .htaccess.
        assert_eq!(n, 10);
        assert_eq!(mode_of(&root), 0o750);
        assert_eq!(mode_of(&root.join("occ")), 0o740);
        assert_eq!(mode_of(&root.join("index.php")), 0o640);
        assert_eq!(mode_of(&root.join("apps/foo")), 0o750);
        assert_eq!(mode_of(&root.join(".htaccess")), 0o644);
        // Outside, the data folder and the hard-linked twin stay untouched.
        assert_eq!(mode_of(&outside), 0o755);
        assert_eq!(mode_of(&outside.join("shadow")), 0o604);
        assert_eq!(mode_of(&root.join("data/admin/file")), 0o666);
        let id = |p: &Path| {
            let m = std::fs::metadata(p).unwrap();
            (m.dev(), m.ino())
        };
        let owner_of = |p: &Path| owners.iter().rev().find(|(i, _)| *i == id(p)).map(|(_, u)| *u);
        assert_eq!(owner_of(&outside), None);
        assert_eq!(owner_of(&outside.join("shadow")), None);
        assert_eq!(owner_of(&root), Some(0));
        assert_eq!(owner_of(&root.join("lib")), Some(0));
        assert_eq!(owner_of(&root.join("apps/foo")), Some(33));
        assert_eq!(owner_of(&root.join("apps/foo/app.php")), Some(33));
        assert_eq!(owner_of(&root.join("config/config.php")), Some(33));
        assert_eq!(owner_of(&root.join(".htaccess")), Some(33));
    }

    #[test]
    fn apply_skips_the_data_folder_by_identity() {
        let (_dir, root, _outside) = webroot();
        std::fs::create_dir(root.join("store")).unwrap();
        std::fs::write(root.join("store/f"), b"x").unwrap();
        chmod(&root.join("store/f"), 0o666);
        let st = rustix::fs::stat(root.join("store")).unwrap();
        let mut chown = |_: BorrowedFd<'_>, _: u32, _: u32| Ok(());
        let fd = safe_fs::open_dir_nofollow(&root).unwrap();
        apply_tree(fd.as_fd(), &root, Some(safe_fs::file_id(&st)), PermissionMode::Updater, (33, 33), &mut chown).unwrap();
        assert_eq!(mode_of(&root.join("store/f")), 0o666);
        assert_eq!(mode_of(&root.join("lib")), 0o750);
    }

    #[test]
    fn eadir_removal_stays_inside() {
        let (_dir, root, outside) = webroot();
        std::fs::create_dir(outside.join("@eaDir")).unwrap();
        std::fs::create_dir_all(root.join("data/@eaDir")).unwrap();
        let fd = safe_fs::open_dir_nofollow(&root).unwrap();
        assert_eq!(remove_eadir_tree(fd.as_fd()).unwrap(), 2);
        assert!(!root.join("@eaDir").exists());
        assert!(!root.join("lib/@eaDir").exists());
        assert!(root.join("data/@eaDir").exists());
        assert!(outside.join("@eaDir").exists());
    }
}
