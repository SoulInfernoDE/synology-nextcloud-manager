//! File system operations that do not follow symbolic links another user
//! could plant.
//!
//! - New files are created with `O_CREAT|O_EXCL|O_NOFOLLOW` under a random
//!   name in the target folder, written, synced, given owner and mode on the
//!   open descriptor and then renamed into place.
//! - Trees are walked on directory descriptors: every entry is looked up
//!   relative to its open parent without following links, and owner and mode
//!   are set on the opened entry, never by path.

use std::ffi::{CStr, OsStr};
use std::io::{self, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, Dir, FileType, Gid, Mode, OFlags, Stat, Uid};
use rustix::io::Errno;

/// Deepest folder level a walk enters (a guard against crafted trees).
pub const MAX_DEPTH: usize = 128;

fn refused(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, what.to_string())
}

fn random_name(prefix: &str, suffix: &str) -> String {
    use rand_core::RngCore;
    let mut buf = [0u8; 8];
    rand_core::OsRng.fill_bytes(&mut buf);
    format!("{prefix}{}{suffix}", hex::encode(buf))
}

/// Opens a folder for `*at` calls; the last part must not be a link.
pub fn open_dir_nofollow(path: &Path) -> io::Result<OwnedFd> {
    Ok(rustix::fs::open(path, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty())?)
}

/// Opens the folder `rest` below the open folder `root`, no part of it a link.
pub fn open_dir_beneath(root: OwnedFd, rest: &Path) -> io::Result<OwnedFd> {
    let mut dir = root;
    for part in rest.components() {
        let std::path::Component::Normal(name) = part else { return Err(refused("path")) };
        dir = rustix::fs::openat(&dir, name, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty())?;
    }
    Ok(dir)
}

/// Opens the regular file `name` in an open folder, never through a link.
pub fn open_file_at(dir: BorrowedFd<'_>, name: &OsStr, write: bool) -> io::Result<std::fs::File> {
    let access = if write { OFlags::RDWR } else { OFlags::RDONLY };
    let flags = access | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let fd = rustix::fs::openat(dir, name, flags, Mode::empty())?;
    if FileType::from_raw_mode(rustix::fs::fstat(&fd)?.st_mode) != FileType::RegularFile {
        return Err(refused("not a file"));
    }
    Ok(std::fs::File::from(fd))
}

/// Names in an open folder, at most `limit`.
pub fn names_in(dir: BorrowedFd<'_>, limit: usize) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for e in Dir::read_from(dir)?.take(limit) {
        if let Ok(name) = e?.file_name().to_str() {
            names.push(name.to_string());
        }
    }
    Ok(names)
}

/// Renames within an open folder; fails if the new name is taken.
pub fn rename_new_at(dir: BorrowedFd<'_>, from: &OsStr, to: &OsStr) -> io::Result<()> {
    if rustix::fs::statat(dir, to, AtFlags::SYMLINK_NOFOLLOW).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    Ok(rustix::fs::renameat(dir, from, dir, to)?)
}

/// Removes a file (never a folder) in an open folder.
pub fn unlink_at(dir: BorrowedFd<'_>, name: &OsStr) -> io::Result<()> {
    Ok(rustix::fs::unlinkat(dir, name, AtFlags::empty())?)
}

/// Sets owner (if given) and mode on an open file. The owner comes first,
/// because `chown` clears set-id bits.
pub fn set_owner_mode(fd: BorrowedFd<'_>, owner: Option<(u32, u32)>, mode: u32) -> io::Result<()> {
    if let Some((uid, gid)) = owner {
        rustix::fs::fchown(fd, Some(Uid::from_raw(uid)), Some(Gid::from_raw(gid)))?;
    }
    rustix::fs::fchmod(fd, Mode::from_raw_mode(mode))?;
    Ok(())
}

/// Creates a new file in an open folder; fails if anything has that name.
pub fn create_new_at(dir: BorrowedFd<'_>, name: &OsStr, mode: u32) -> io::Result<std::fs::File> {
    let fd = rustix::fs::openat(
        dir,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_raw_mode(mode),
    )?;
    Ok(std::fs::File::from(fd))
}

/// Writes `name` in the open folder `dir` through an exclusive temporary
/// file and a rename. A symbolic link in place of the target is refused.
pub fn write_atomic_at(dir: BorrowedFd<'_>, name: &OsStr, bytes: &[u8], mode: u32, owner: Option<(u32, u32)>) -> io::Result<()> {
    if name.is_empty() || name == "." || name == ".." || name.as_bytes().contains(&b'/') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "file name"));
    }
    if let Ok(st) = rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)
        && FileType::from_raw_mode(st.st_mode) == FileType::Symlink
    {
        return Err(refused("target is a symbolic link"));
    }
    let (tmp, mut file) = {
        let mut attempt = 0;
        loop {
            let tmp = random_name(".ncm-", ".tmp");
            match create_new_at(dir, OsStr::new(&tmp), 0o600) {
                Ok(f) => break (tmp, f),
                Err(e) if e.raw_os_error() == Some(Errno::EXIST.raw_os_error()) && attempt < 16 => attempt += 1,
                Err(e) => return Err(e),
            }
        }
    };
    let result = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        set_owner_mode(file.as_fd(), owner, mode)?;
        file.sync_all()?;
        rustix::fs::renameat(dir, tmp.as_str(), dir, name)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = rustix::fs::unlinkat(dir, tmp.as_str(), AtFlags::empty());
    } else {
        let _ = rustix::fs::fsync(dir);
    }
    result
}

/// Writes a file atomically: see [`write_atomic_at`]. The folder is created
/// if it is missing.
pub fn write_atomic(path: &Path, bytes: &[u8], mode: u32, owner: Option<(u32, u32)>) -> io::Result<()> {
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let name = path.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "file name"))?;
    std::fs::create_dir_all(dir)?;
    let dir_fd = rustix::fs::open(dir, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?;
    write_atomic_at(dir_fd.as_fd(), name, bytes, mode, owner)
}

/// A new folder with a random name that only root writes to, removed with
/// its content when dropped.
pub struct PrivateDir {
    parent: OwnedFd,
    name: String,
    fd: OwnedFd,
    path: PathBuf,
}

impl PrivateDir {
    /// Creates `<parent>/<prefix><random>` with owner and mode. Safe in
    /// folders others may write to (such as a shared temporary folder).
    pub fn create(parent: &Path, prefix: &str, mode: u32, owner: (u32, u32)) -> io::Result<Self> {
        let parent_fd = rustix::fs::open(parent, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?;
        let mut attempt = 0;
        let name = loop {
            let name = random_name(prefix, "");
            match rustix::fs::mkdirat(&parent_fd, name.as_str(), Mode::from_raw_mode(0o700)) {
                Ok(()) => break name,
                Err(Errno::EXIST) if attempt < 16 => attempt += 1,
                Err(e) => return Err(e.into()),
            }
        };
        let opened = rustix::fs::openat(
            &parent_fd,
            name.as_str(),
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        );
        let fd = match opened {
            Ok(fd) => fd,
            Err(e) => {
                let _ = rustix::fs::unlinkat(&parent_fd, name.as_str(), AtFlags::REMOVEDIR);
                return Err(e.into());
            }
        };
        let dir = Self { path: parent.join(&name), parent: parent_fd, name, fd };
        // Someone may have swapped the fresh folder: it must still be ours.
        let st = rustix::fs::fstat(&dir.fd)?;
        if st.st_uid != rustix::process::geteuid().as_raw() {
            return Err(refused("private folder was replaced"));
        }
        set_owner_mode(dir.fd.as_fd(), Some(owner), mode)?;
        Ok(dir)
    }

    pub fn fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }

    /// Path of the folder, for programs that take a path. Entries inside are
    /// created through [`Self::fd`].
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Path of the folder through this process's descriptor: stays valid
    /// even if the folder is renamed.
    pub fn fd_path(&self) -> PathBuf {
        use std::os::fd::AsRawFd;
        PathBuf::from(format!("/proc/{}/fd/{}", std::process::id(), self.fd.as_raw_fd()))
    }

    /// The open folder this one was created in.
    pub fn parent_fd(&self) -> BorrowedFd<'_> {
        self.parent.as_fd()
    }

    /// Moves `name` out of this folder to `new_name` in the parent folder.
    pub fn rename_to_parent(&self, name: &str, new_name: &OsStr) -> io::Result<()> {
        Ok(rustix::fs::renameat(&self.fd, name, &self.parent, new_name)?)
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = clear_dir(self.fd.as_fd(), 0);
        let _ = rustix::fs::unlinkat(&self.parent, self.name.as_str(), AtFlags::REMOVEDIR);
    }
}

fn entry_name(entry: &rustix::fs::DirEntry) -> Option<&CStr> {
    let name = entry.file_name();
    (name.to_bytes() != b"." && name.to_bytes() != b"..").then_some(name)
}

/// Removes everything inside an open folder without following links.
pub fn clear_dir(dir: BorrowedFd<'_>, depth: usize) -> io::Result<()> {
    if depth > MAX_DEPTH {
        return Err(refused("folder too deep"));
    }
    let mut entries = Dir::read_from(dir)?;
    while let Some(entry) = entries.read() {
        let entry = entry?;
        let Some(name) = entry_name(&entry) else { continue };
        remove_tree_at(dir, name, depth + 1)?;
    }
    Ok(())
}

/// Removes `name` in the open folder `parent`: a folder with its content,
/// anything else (links included) as a single entry.
pub fn remove_tree_at(parent: BorrowedFd<'_>, name: &CStr, depth: usize) -> io::Result<()> {
    let opened = rustix::fs::openat(parent, name, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty());
    match opened {
        Ok(fd) => {
            clear_dir(fd.as_fd(), depth)?;
            drop(fd);
            Ok(rustix::fs::unlinkat(parent, name, AtFlags::REMOVEDIR)?)
        }
        Err(Errno::NOTDIR | Errno::LOOP) => Ok(rustix::fs::unlinkat(parent, name, AtFlags::empty())?),
        Err(Errno::NOENT) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Device and inode of a file (the field widths differ between targets).
#[allow(clippy::useless_conversion)]
pub fn file_id(st: &Stat) -> (u64, u64) {
    (u64::from(st.st_dev), u64::from(st.st_ino))
}

/// Owner and mode for one entry of a walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub uid: u32,
    pub gid: u32,
    /// `None` keeps the mode.
    pub mode: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
}

/// One entry as the walk's decision sees it.
pub struct Entry<'a> {
    /// Level of the folder the entry is in (0: the root).
    pub depth: usize,
    pub name: &'a OsStr,
    pub kind: Kind,
    pub stat: &'a Stat,
}

/// Decision of a walk for one entry: the change and the context for a
/// folder's content, or `None` to leave the entry alone.
pub type Decide<'a, C> = dyn FnMut(&C, &Entry<'_>) -> Option<(Change, C)> + 'a;

/// Sets the owner of an open entry; tests replace it (they do not run as root).
pub type Chown<'a> = dyn FnMut(BorrowedFd<'_>, u32, u32) -> io::Result<()> + 'a;

/// The real `fchown`.
pub fn fchown(fd: BorrowedFd<'_>, uid: u32, gid: u32) -> io::Result<()> {
    Ok(rustix::fs::fchown(fd, Some(Uid::from_raw(uid)), Some(Gid::from_raw(gid)))?)
}

fn apply(fd: BorrowedFd<'_>, change: Change, path: &Path, chown: &mut Chown<'_>) -> Result<(), String> {
    chown(fd, change.uid, change.gid).map_err(|e| format!("chown {}: {e}", path.display()))?;
    if let Some(mode) = change.mode {
        rustix::fs::fchmod(fd, Mode::from_raw_mode(mode)).map_err(|e| format!("chmod {}: {e}", path.display()))?;
    }
    Ok(())
}

struct Frame<C> {
    dir: Dir,
    ctx: C,
    change: Change,
    path: PathBuf,
    depth: usize,
}

/// Walks the tree below the open folder `root` and changes owner and mode of
/// folders and regular files. `decide` sees each entry with the context of
/// its folder and returns the change and the context for a folder's
/// content, or `None` to leave the entry alone (a folder is then not
/// entered). Links and special files are never touched, nor are regular
/// files with more than one hard link (they may be another file's twin).
/// A folder is changed after its content, so a folder that was not writable
/// by others stays so while its content is handled. Returns the number of
/// changed entries, the root included.
pub fn walk<C>(
    root: BorrowedFd<'_>,
    root_path: &Path,
    root_change: Change,
    root_ctx: C,
    decide: &mut Decide<'_, C>,
    chown: &mut Chown<'_>,
) -> Result<u64, String> {
    let st = rustix::fs::fstat(root).map_err(|e| e.to_string())?;
    if FileType::from_raw_mode(st.st_mode) != FileType::Directory {
        return Err("not-a-folder".into());
    }
    let dir = Dir::read_from(root).map_err(|e| format!("{}: {e}", root_path.display()))?;
    let mut stack = vec![Frame { dir, ctx: root_ctx, change: root_change, path: root_path.to_path_buf(), depth: 0 }];
    let mut changed = 0u64;
    while let Some(top) = stack.last_mut() {
        let entry = match top.dir.read() {
            Some(entry) => entry.map_err(|e| format!("{}: {e}", top.path.display()))?,
            None => {
                if let Some(done) = stack.pop() {
                    let fd = done.dir.fd().map_err(|e| e.to_string())?;
                    apply(fd, done.change, &done.path, chown)?;
                    changed += 1;
                }
                continue;
            }
        };
        let Some(name_c) = entry_name(&entry) else { continue };
        let name = OsStr::from_bytes(name_c.to_bytes());
        let parent = top.dir.fd().map_err(|e| e.to_string())?;
        let st = match rustix::fs::statat(parent, name_c, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => st,
            Err(Errno::NOENT) => continue,
            Err(e) => return Err(format!("stat {}: {e}", top.path.join(name).display())),
        };
        let kind = match FileType::from_raw_mode(st.st_mode) {
            FileType::Directory => Kind::Dir,
            FileType::RegularFile => Kind::File,
            _ => continue,
        };
        let Some((change, ctx)) = decide(&top.ctx, &Entry { depth: top.depth, name, kind, stat: &st }) else { continue };
        let path = top.path.join(name);
        let depth = top.depth + 1;
        match kind {
            Kind::Dir => {
                if depth > MAX_DEPTH {
                    return Err(format!("too-deep: {}", path.display()));
                }
                let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
                let fd = match rustix::fs::openat(parent, name_c, flags, Mode::empty()) {
                    Ok(fd) => fd,
                    // Gone or replaced by something else since the lookup.
                    Err(Errno::NOENT | Errno::LOOP | Errno::NOTDIR) => continue,
                    Err(e) => return Err(format!("open {}: {e}", path.display())),
                };
                let dir = Dir::new(fd).map_err(|e| e.to_string())?;
                stack.push(Frame { dir, ctx, change, path, depth });
            }
            Kind::File => {
                let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
                let fd = match rustix::fs::openat(parent, name_c, flags, Mode::empty()) {
                    Ok(fd) => fd,
                    Err(Errno::NOENT | Errno::LOOP | Errno::NXIO) => continue,
                    Err(e) => return Err(format!("open {}: {e}", path.display())),
                };
                let st = rustix::fs::fstat(&fd).map_err(|e| e.to_string())?;
                if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile || st.st_nlink > 1 {
                    continue;
                }
                apply(fd.as_fd(), change, &path, chown)?;
                changed += 1;
            }
        }
    }
    Ok(changed)
}

/// One entry of a read-only walk; paths are relative to the root.
pub enum Seen<'a> {
    Dir {
        rel: &'a str,
        stat: &'a Stat,
    },
    /// A regular file, opened without following links.
    File {
        rel: &'a str,
        stat: &'a Stat,
        file: std::fs::File,
    },
    /// A symbolic link and its target (not followed).
    Link {
        rel: &'a str,
        stat: &'a Stat,
        target: &'a str,
    },
    /// A special file or a name that is not UTF-8; never opened.
    Other,
}

/// Walks the tree below the open folder `root` without following links
/// and without changing anything. `visit` answers for a folder whether to
/// enter it; regular files come opened (`O_NOFOLLOW`, still regular after
/// opening). A folder is seen before its content.
pub fn read_walk(root: BorrowedFd<'_>, visit: &mut dyn FnMut(Seen<'_>) -> Result<bool, String>) -> Result<(), String> {
    let dir = Dir::read_from(root).map_err(|e| e.to_string())?;
    let mut stack: Vec<(Dir, String, usize)> = vec![(dir, String::new(), 0)];
    while let Some((top, prefix, depth)) = stack.last_mut() {
        let entry = match top.read() {
            Some(entry) => entry.map_err(|e| format!("{prefix}: {e}"))?,
            None => {
                stack.pop();
                continue;
            }
        };
        let Some(name_c) = entry_name(&entry) else { continue };
        let Ok(name) = std::str::from_utf8(name_c.to_bytes()) else {
            visit(Seen::Other)?;
            continue;
        };
        let rel = if prefix.is_empty() { name.to_string() } else { format!("{prefix}/{name}") };
        let parent = top.fd().map_err(|e| e.to_string())?;
        let st = match rustix::fs::statat(parent, name_c, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => st,
            Err(Errno::NOENT) => continue,
            Err(e) => return Err(format!("stat {rel}: {e}")),
        };
        let depth = *depth + 1;
        match FileType::from_raw_mode(st.st_mode) {
            FileType::Directory => {
                if !visit(Seen::Dir { rel: &rel, stat: &st })? {
                    continue;
                }
                if depth > MAX_DEPTH {
                    return Err(format!("too-deep: {rel}"));
                }
                let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
                let fd = match rustix::fs::openat(parent, name_c, flags, Mode::empty()) {
                    Ok(fd) => fd,
                    Err(Errno::NOENT | Errno::LOOP | Errno::NOTDIR) => continue,
                    Err(e) => return Err(format!("open {rel}: {e}")),
                };
                let dir = Dir::new(fd).map_err(|e| e.to_string())?;
                stack.push((dir, rel, depth));
            }
            FileType::RegularFile => {
                let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
                let fd = match rustix::fs::openat(parent, name_c, flags, Mode::empty()) {
                    Ok(fd) => fd,
                    Err(Errno::NOENT | Errno::LOOP | Errno::NXIO) => continue,
                    Err(e) => return Err(format!("open {rel}: {e}")),
                };
                let st = rustix::fs::fstat(&fd).map_err(|e| e.to_string())?;
                if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
                    visit(Seen::Other)?;
                    continue;
                }
                visit(Seen::File { rel: &rel, stat: &st, file: std::fs::File::from(fd) })?;
            }
            FileType::Symlink => match rustix::fs::readlinkat(parent, name_c, Vec::new()) {
                Ok(target) => match target.to_str() {
                    Ok(target) => {
                        visit(Seen::Link { rel: &rel, stat: &st, target })?;
                    }
                    Err(_) => {
                        visit(Seen::Other)?;
                    }
                },
                Err(Errno::NOENT) => {}
                Err(e) => return Err(format!("readlink {rel}: {e}")),
            },
            _ => {
                visit(Seen::Other)?;
            }
        }
    }
    Ok(())
}

/// Opens the regular file `rel` below the open folder `root`, every part
/// looked up without following links.
pub fn open_beneath(root: BorrowedFd<'_>, rel: &str) -> io::Result<std::fs::File> {
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..") || parts.len() > MAX_DEPTH {
        return Err(refused("path"));
    }
    let (last, dirs) = parts.split_last().ok_or_else(|| refused("path"))?;
    let mut current: Option<OwnedFd> = None;
    for d in dirs {
        let at = current.as_ref().map_or(root, AsFd::as_fd);
        let fd = rustix::fs::openat(at, *d, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty())?;
        current = Some(fd);
    }
    let at = current.as_ref().map_or(root, AsFd::as_fd);
    let fd = rustix::fs::openat(
        at,
        *last,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let st = rustix::fs::fstat(&fd)?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err(refused("not a file"));
    }
    Ok(std::fs::File::from(fd))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    fn mode_of(p: &Path) -> u32 {
        std::fs::symlink_metadata(p).unwrap().mode() & 0o7777
    }

    #[test]
    fn write_atomic_writes_with_mode() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.json");
        write_atomic(&p, b"one", 0o640, None).unwrap();
        write_atomic(&p, b"two", 0o600, None).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(mode_of(&p), 0o600);
        // No temporary file is left behind.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn write_atomic_ignores_planted_temporary_links() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::write(&victim, b"keep").unwrap();
        std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o644)).unwrap();
        // The old, predictable temporary names.
        for tmp in [".report.tmp", ".report.tar.gz.tmp", ".ncm-.tmp"] {
            std::os::unix::fs::symlink(&victim, dir.path().join(tmp)).unwrap();
        }
        let p = dir.path().join("report.tar.gz");
        write_atomic(&p, b"new", 0o600, None).unwrap();
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep");
        assert_eq!(mode_of(&victim), 0o644);
        assert!(!std::fs::symlink_metadata(&p).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&p).unwrap(), b"new");
    }

    #[test]
    fn write_atomic_refuses_a_link_as_target() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::write(&victim, b"keep").unwrap();
        let p = dir.path().join("target");
        std::os::unix::fs::symlink(&victim, &p).unwrap();
        assert!(write_atomic(&p, b"new", 0o600, None).is_err());
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn private_dir_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let uid = rustix::process::geteuid().as_raw();
        let gid = rustix::process::getegid().as_raw();
        let path = {
            let p = PrivateDir::create(dir.path(), "x-", 0o750, (uid, gid)).unwrap();
            assert_eq!(mode_of(p.path()), 0o750);
            write_atomic_at(p.fd(), OsStr::new("f"), b"x", 0o640, None).unwrap();
            std::fs::create_dir(p.path().join("sub")).unwrap();
            std::os::unix::fs::symlink(dir.path(), p.path().join("sub/link")).unwrap();
            assert_eq!(std::fs::read(p.fd_path().join("f")).unwrap(), b"x");
            p.path().to_path_buf()
        };
        assert!(!path.exists());
        assert!(dir.path().exists());
    }

    #[test]
    fn remove_tree_does_not_follow_links() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("keep"), b"x").unwrap();
        let tree = dir.path().join("tree");
        std::fs::create_dir_all(tree.join("a/b")).unwrap();
        std::os::unix::fs::symlink(&outside, tree.join("a/link")).unwrap();
        let fd = open_dir_nofollow(dir.path()).unwrap();
        remove_tree_at(fd.as_fd(), c"tree", 0).unwrap();
        assert!(!tree.exists());
        assert!(outside.join("keep").exists());
    }

    #[test]
    fn walk_changes_modes_and_skips_links_and_twins() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("secret"), b"x").unwrap();
        std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(outside.join("secret"), std::fs::Permissions::from_mode(0o644)).unwrap();
        let root = dir.path().join("root");
        std::fs::create_dir_all(root.join("apps/foo")).unwrap();
        std::fs::write(root.join("apps/foo/x.php"), b"x").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("apps/evil")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret"), root.join("apps/evil-file")).unwrap();
        std::fs::hard_link(outside.join("secret"), root.join("apps/twin")).unwrap();

        let mut owned = Vec::new();
        let mut chown = |fd: BorrowedFd<'_>, _: u32, _: u32| {
            let st = rustix::fs::fstat(fd)?;
            owned.push((st.st_dev, st.st_ino));
            Ok(())
        };
        let change = Change { uid: 0, gid: 0, mode: Some(0o700) };
        let file_change = Change { uid: 0, gid: 0, mode: Some(0o600) };
        let fd = open_dir_nofollow(&root).unwrap();
        let n = walk(
            fd.as_fd(),
            &root,
            change,
            (),
            &mut |_, e: &Entry<'_>| Some((if e.kind == Kind::Dir { change } else { file_change }, ())),
            &mut chown,
        )
        .unwrap();
        // root, apps, apps/foo, apps/foo/x.php
        assert_eq!(n, 4);
        assert_eq!(mode_of(&root.join("apps/foo")), 0o700);
        assert_eq!(mode_of(&root.join("apps/foo/x.php")), 0o600);
        assert_eq!(mode_of(&outside), 0o755);
        assert_eq!(mode_of(&outside.join("secret")), 0o644);
        let secret = std::fs::metadata(outside.join("secret")).unwrap();
        let outside_meta = std::fs::metadata(&outside).unwrap();
        assert!(!owned.contains(&(secret.dev(), secret.ino())));
        assert!(!owned.contains(&(outside_meta.dev(), outside_meta.ino())));
        assert_eq!(owned.len(), 4);
    }

    #[test]
    fn read_walk_sees_folders_first_and_skips_links() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::create_dir_all(root.join("skip")).unwrap();
        std::fs::write(root.join("a/b/f.txt"), "hello").unwrap();
        std::fs::write(root.join("skip/x"), "x").unwrap();
        std::fs::write(root.join("top"), "t").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", root.join("a/link")).unwrap();
        let fd = open_dir_nofollow(root).unwrap();
        let mut seen = Vec::new();
        let mut other = 0;
        read_walk(fd.as_fd(), &mut |s| {
            match s {
                Seen::Dir { rel, .. } => {
                    seen.push(format!("d:{rel}"));
                    return Ok(rel != "skip");
                }
                Seen::File { rel, mut file, .. } => {
                    let mut text = String::new();
                    std::io::Read::read_to_string(&mut file, &mut text).unwrap();
                    seen.push(format!("f:{rel}={text}"));
                }
                Seen::Link { rel, target, .. } => seen.push(format!("l:{rel}->{target}")),
                Seen::Other => other += 1,
            }
            Ok(true)
        })
        .unwrap();
        seen.sort();
        assert_eq!(seen, ["d:a", "d:a/b", "d:skip", "f:a/b/f.txt=hello", "f:top=t", "l:a/link->/etc/passwd"]);
        assert_eq!(other, 0);
        let pos = |x: &str| seen.iter().position(|s| s == x).unwrap();
        assert!(pos("d:a/b") < pos("f:a/b/f.txt=hello"));
    }

    #[test]
    fn open_beneath_refuses_links_and_dots() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::write(root.join("a/f"), "ok").unwrap();
        std::os::unix::fs::symlink(root.join("a"), root.join("l")).unwrap();
        std::os::unix::fs::symlink(root.join("a/f"), root.join("a/lf")).unwrap();
        let fd = open_dir_nofollow(root).unwrap();
        assert!(open_beneath(fd.as_fd(), "a/f").is_ok());
        assert!(open_beneath(fd.as_fd(), "l/f").is_err());
        assert!(open_beneath(fd.as_fd(), "a/lf").is_err());
        assert!(open_beneath(fd.as_fd(), "a/../a/f").is_err());
        assert!(open_beneath(fd.as_fd(), "a").is_err());
    }
}
