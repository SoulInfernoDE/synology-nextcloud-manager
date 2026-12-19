//! Move packages (see `ncm_core::movepkg`): written, listed and removed by
//! the helper only. Secrets, `config.php` and the dump are encrypted while
//! they are written; nothing of them reaches a disk or the agent in clear.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::{self, BufWriter, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::Path;
use std::process::Stdio;

use age::secrecy::SecretString;
use ncm_api::InstanceKind;
use ncm_core::movepkg::{self, Contents, FolderCount, Inventory, Manifest, PackageKind, PartFile, Sample, WebStationPart};
use ncm_core::protocol::{BlockFile, InstanceRef, ManagedFile};
use rustix::fs::{AtFlags, Mode};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{facts, files, notify, observe, ops, sys, tasks, webstation};
use crate::safe_fs::{self, Seen};

/// scrypt work factor `N = 2^18`: 256 MiB of memory to open a part, which
/// the smallest NAS can still spare. age's own choice follows the speed of
/// the NAS that writes and may ask more than the target has.
pub const WORK_FACTOR: u8 = 18;

/// Largest `config/*.php` file read.
const MAX_CONFIG_FILE: u64 = 1 << 20;

/// Counts the bytes going through and their SHA-256.
struct Counted<W: Write> {
    inner: W,
    hasher: Sha256,
    size: u64,
}

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.size += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// What the parts are encrypted with.
pub enum Lock<'a> {
    Passphrase(&'a str),
    /// A public key; whoever writes the package cannot open it again.
    Recipient(age::pq::Recipient),
}

/// A public age key with a valid checksum.
pub fn parse_recipient(text: &str) -> Option<age::pq::Recipient> {
    ncm_core::movepkg::recipient_form(text).then(|| text.parse().ok()).flatten()
}

/// A new key pair: secret key and public key.
pub fn new_key() -> (String, String) {
    use age::secrecy::ExposeSecret;
    let identity = age::pq::Identity::generate();
    (identity.to_string().expose_secret().to_string(), identity.to_public().to_string())
}

/// Where and how the parts are written.
pub struct Target<'a> {
    pub dir: BorrowedFd<'a>,
    pub lock: Lock<'a>,
    pub log_n: u8,
    /// Owner of the files (root and the administrators' group); `None` in tests.
    pub owner: Option<(u32, u32)>,
}

fn create(t: &Target<'_>, name: &str) -> Result<std::fs::File, String> {
    let file = safe_fs::create_new_at(t.dir, OsStr::new(name), 0o640).map_err(|e| format!("{name}: {e}"))?;
    safe_fs::set_owner_mode(file.as_fd(), t.owner, 0o640).map_err(|e| format!("{name}: {e}"))?;
    Ok(file)
}

/// Writes one encrypted part; `fill` writes the clear content into the
/// stream. Answers what `fill` answered and the part's size and checksum.
pub fn encrypt_part<T>(
    t: &Target<'_>,
    name: &str,
    fill: impl FnOnce(&mut dyn Write) -> Result<T, String>,
) -> Result<(T, PartFile), String> {
    let file = create(t, name)?;
    let counted = Counted { inner: BufWriter::with_capacity(1 << 20, file), hasher: Sha256::new(), size: 0 };
    let recipient: Box<dyn age::Recipient> = match &t.lock {
        Lock::Passphrase(p) => {
            let mut r = age::scrypt::Recipient::new(SecretString::from((*p).to_owned()));
            r.set_work_factor(t.log_n);
            Box::new(r)
        }
        Lock::Recipient(r) => Box::new(r.clone()),
    };
    let encryptor = age::Encryptor::with_recipients(std::iter::once(recipient.as_ref())).map_err(|e| e.to_string())?;
    let mut stream = encryptor.wrap_output(counted).map_err(|e| e.to_string())?;
    let answer = fill(&mut stream)?;
    let mut counted = stream.finish().map_err(|e| format!("{name}: {e}"))?;
    counted.flush().map_err(|e| format!("{name}: {e}"))?;
    let Counted { inner, hasher, size } = counted;
    let file = inner.into_inner().map_err(|e| format!("{name}: {e}"))?;
    file.sync_all().map_err(|e| format!("{name}: {e}"))?;
    Ok((answer, PartFile { name: name.into(), size, sha256: hex::encode(hasher.finalize()) }))
}

/// Opens an encrypted part, with its passphrase or a secret age key.
pub fn decrypt_part<R: Read>(file: R, passphrase: &str) -> Result<impl Read + use<R>, String> {
    let decryptor = age::Decryptor::new(io::BufReader::new(file)).map_err(|e| format!("move-part-invalid: {e}"))?;
    let identity: Box<dyn age::Identity> = if passphrase.starts_with(ncm_core::movepkg::SECRET_KEY_PREFIX) {
        Box::new(passphrase.parse::<age::pq::Identity>().map_err(|e| format!("move-passphrase: {e}"))?)
    } else {
        let mut i = age::scrypt::Identity::new(SecretString::from(passphrase.to_owned()));
        i.set_max_work_factor(WORK_FACTOR + 2);
        Box::new(i)
    };
    decryptor.decrypt(std::iter::once(identity.as_ref())).map_err(|e| format!("move-passphrase: {e}"))
}

/// What went into the program part.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ProgramCount {
    pub files: u64,
    pub bytes: u64,
    /// Relative links that stay inside the folder (Nextcloud ships some).
    pub links: u64,
    /// Other links and special files, left out.
    pub skipped: u64,
}

/// Modification time (the field's width differs between targets).
#[allow(clippy::useless_conversion)]
fn mtime(stat: &rustix::fs::Stat) -> i64 {
    i64::from(stat.st_mtime)
}

/// Size of a regular file (the field's width differs between targets).
#[allow(clippy::useless_conversion)]
fn size_of(stat: &rustix::fs::Stat) -> u64 {
    u64::try_from(i64::from(stat.st_size)).unwrap_or(0)
}

/// Reads exactly `left` bytes: a file that became shorter while it was
/// read is an error, not a cut-off entry in the archive.
struct Exact<R: Read> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Exact<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Ok(0);
        }
        let max = usize::try_from(self.left).unwrap_or(usize::MAX).min(buf.len());
        let n = self.inner.read(&mut buf[..max])?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "file changed while it was read"));
        }
        self.left -= n as u64;
        Ok(n)
    }
}

#[allow(clippy::useless_conversion)]
fn tar_header(stat: &rustix::fs::Stat, kind: tar::EntryType, size: u64) -> tar::Header {
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(kind);
    h.set_size(size);
    h.set_mode(u32::from(stat.st_mode) & 0o7777);
    h.set_mtime(u64::try_from(mtime(stat)).unwrap_or(0));
    h.set_uid(u64::from(stat.st_uid));
    h.set_gid(u64::from(stat.st_gid));
    h
}

/// Writes the program folder below `root` as tar: folders and regular files
/// that [`movepkg::program_entry`] lets in, without the folder whose device
/// and inode is `skip` (a data folder inside the webroot).
pub fn write_program(root: BorrowedFd<'_>, skip: Option<(u64, u64)>, out: &mut dyn Write) -> Result<ProgramCount, String> {
    let mut count = ProgramCount::default();
    let mut tar = tar::Builder::new(out);
    tar.mode(tar::HeaderMode::Complete);
    safe_fs::read_walk(root, &mut |seen| match seen {
        Seen::Dir { rel, stat } => {
            if skip == Some(safe_fs::file_id(stat)) || !movepkg::program_entry(rel, true) {
                return Ok(false);
            }
            let mut h = tar_header(stat, tar::EntryType::Directory, 0);
            tar.append_data(&mut h, format!("{rel}/"), io::empty()).map_err(|e| format!("{rel}: {e}"))?;
            Ok(true)
        }
        Seen::File { rel, stat, file } => {
            if !movepkg::program_entry(rel, false) {
                return Ok(true);
            }
            let size = size_of(stat);
            let mut h = tar_header(stat, tar::EntryType::Regular, size);
            // A file that changes while it is read fails the package
            // instead of going in cut off.
            tar.append_data(&mut h, rel, Exact { inner: file, left: size }).map_err(|e| format!("{rel}: {e}"))?;
            count.files += 1;
            count.bytes += size;
            Ok(true)
        }
        Seen::Link { rel, stat, target } => {
            if !movepkg::program_entry(rel, false) || !movepkg::link_inside(rel, target) {
                count.skipped += 1;
                return Ok(true);
            }
            let mut h = tar_header(stat, tar::EntryType::Symlink, 0);
            tar.append_link(&mut h, rel, target).map_err(|e| format!("{rel}: {e}"))?;
            count.links += 1;
            Ok(true)
        }
        Seen::Other => {
            count.skipped += 1;
            Ok(true)
        }
    })?;
    tar.into_inner().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())?;
    Ok(count)
}

/// Counts the data folder below `root` per folder at its top and takes the
/// checksums of up to [`movepkg::SAMPLES`] files picked at random.
pub fn inventory(root: BorrowedFd<'_>) -> Result<Inventory, String> {
    use rand_core::RngCore;
    let mut folders: BTreeMap<String, FolderCount> = BTreeMap::new();
    let mut reservoir: Vec<(String, u64)> = Vec::new();
    let mut seen_files = 0u64;
    let mut inv = Inventory::default();
    safe_fs::read_walk(root, &mut |seen| {
        match seen {
            Seen::Dir { rel, .. } => {
                // DSM's index folders differ between two NAS.
                if rel.split('/').any(|p| p == "@eaDir" || p == "#recycle" || p == "#snapshot") {
                    return Ok(false);
                }
                if !rel.contains('/') {
                    folders.entry(rel.to_string()).or_insert_with(|| FolderCount { name: rel.to_string(), ..Default::default() });
                }
                return Ok(true);
            }
            Seen::File { rel, stat, .. } => {
                let top = rel.split_once('/').map_or("", |(t, _)| t);
                if movepkg::DATA_MARKERS.contains(&rel) {
                    inv.marker = true;
                }
                let size = size_of(stat);
                let f = folders.entry(top.to_string()).or_insert_with(|| FolderCount { name: top.to_string(), ..Default::default() });
                f.files += 1;
                f.bytes += size;
                f.newest = f.newest.max(mtime(stat));
                if size <= movepkg::SAMPLE_MAX_BYTES {
                    seen_files += 1;
                    if reservoir.len() < movepkg::SAMPLES {
                        reservoir.push((rel.to_string(), size));
                    } else {
                        let pick = rand_core::OsRng.next_u64() % seen_files;
                        if let Ok(i) = usize::try_from(pick)
                            && i < movepkg::SAMPLES
                        {
                            reservoir[i] = (rel.to_string(), size);
                        }
                    }
                }
            }
            Seen::Link { .. } | Seen::Other => inv.skipped += 1,
        }
        Ok(true)
    })?;
    for (path, _) in reservoir {
        // A file removed meanwhile is simply not a sample.
        let Ok(mut file) = safe_fs::open_beneath(root, &path) else { continue };
        let mut hasher = Sha256::new();
        let size = io::copy(&mut file, &mut hasher).map_err(|e| e.to_string())?;
        inv.samples.push(Sample { path, size, sha256: hex::encode(hasher.finalize()) });
    }
    inv.folders = folders.into_values().collect();
    Ok(inv)
}

/// `config/config.php` and `config/*.config.php` below the webroot.
pub fn config_files(webroot: BorrowedFd<'_>) -> Result<BTreeMap<String, String>, String> {
    let config = rustix::fs::openat(
        webroot,
        "config",
        rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::DIRECTORY | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| format!("config: {e}"))?;
    let mut out = BTreeMap::new();
    let mut dir = rustix::fs::Dir::read_from(&config).map_err(|e| e.to_string())?;
    while let Some(entry) = dir.read() {
        let entry = entry.map_err(|e| e.to_string())?;
        let Ok(name) = std::str::from_utf8(entry.file_name().to_bytes()) else { continue };
        if !movepkg::config_file_name(name) {
            continue;
        }
        let Ok(file) = safe_fs::open_beneath(config.as_fd(), name) else { continue };
        let mut text = String::new();
        file.take(MAX_CONFIG_FILE).read_to_string(&mut text).map_err(|e| format!("{name}: {e}"))?;
        out.insert(name.to_string(), text);
    }
    if !out.contains_key("config.php") {
        return Err("config-missing".into());
    }
    Ok(out)
}

/// What PHP says about the installation.
struct Installation {
    /// As PHP sees it (inside the container for container installations).
    data: String,
    db_kind: String,
    version: String,
    /// Major and minor version of its PHP.
    php: String,
}

fn installation(i: &InstanceRef) -> Result<Installation, String> {
    let code = "$CONFIG=[];include 'config/config.php';include 'version.php';echo \"\\n@@NCM@@\".json_encode(['d'=>$CONFIG['datadirectory']??'','t'=>$CONFIG['dbtype']??'','v'=>$OC_VersionString??'','p'=>PHP_MAJOR_VERSION.'.'.PHP_MINOR_VERSION]);";
    let out = observe::php_code(i, code, 60);
    let v: Value = out.stdout.split_once("@@NCM@@").and_then(|(_, j)| serde_json::from_str(j.trim()).ok()).ok_or("nextcloud-config")?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    Ok(Installation { data: s("d"), db_kind: s("t"), version: s("v"), php: s("p") })
}

/// The folders of an installation on this NAS.
struct Place {
    webroot: String,
    data: String,
    /// Container installations: what their compose file mounts.
    docker: Option<movepkg::DockerPaths>,
}

fn place(i: &InstanceRef, nc: &Installation) -> Result<Place, String> {
    let real = |p: &str, what: &str| {
        std::fs::canonicalize(p).map(|r| r.to_string_lossy().into_owned()).map_err(|e| format!("{what}-missing: {e}"))
    };
    if i.kind == InstanceKind::Native {
        let (webroot, _) = observe::native_target(&i.path)?;
        return Ok(Place { webroot, data: real(&nc.data, "data")?, docker: None });
    }
    if i.kind != InstanceKind::Docker {
        return Err("move-native-only".into());
    }
    observe::check_container(i)?;
    // Only projects the manager wrote: a foreign compose file is never
    // started as root on the new NAS.
    let files = project_files(&i.path);
    let compose = files.get("compose.yaml").ok_or("move-docker-foreign")?;
    let d = movepkg::docker_paths(compose).ok_or("move-docker-foreign")?;
    let webroot = real(&d.webroot, "webroot")?;
    if !ncm_core::validate::valid_managed_path(&webroot) || !Path::new(&webroot).join("occ").is_file() {
        return Err("path-refused".into());
    }
    Ok(Place { webroot, data: real(&d.data, "data")?, docker: Some(d) })
}

/// Writes the database dump into the stream; answers the server version
/// from the dump's header.
fn write_dump(i: &InstanceRef, out: &mut dyn Write) -> Result<String, String> {
    let (mut cmd, _) = ops::dump_command(i)?;
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let mut stderr = child.stderr.take().ok_or("dump-stderr")?;
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.by_ref().take(64 << 10).read_to_string(&mut text);
        let _ = io::copy(&mut stderr, &mut io::sink());
        text
    });
    let mut stdout = child.stdout.take().ok_or("dump-stdout")?;
    let mut head = Vec::new();
    let mut buf = vec![0u8; 1 << 20];
    let copied = loop {
        let n = match stdout.read(&mut buf) {
            Ok(0) => break Ok(()),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => break Err(e.to_string()),
        };
        if head.len() < 4096 {
            head.extend_from_slice(&buf[..n.min(4096 - head.len())]);
        }
        if let Err(e) = out.write_all(&buf[..n]) {
            break Err(e.to_string());
        }
    };
    if copied.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let errors = errors.join().unwrap_or_default();
    copied?;
    if !status.success() {
        return Err(format!("dump-failed: {}", ncm_core::secrets::mask_and_shorten(&files::mask(&errors), 500)));
    }
    Ok(movepkg::dump_server_version(&String::from_utf8_lossy(&head)))
}

fn web_station_part(webroot: &str) -> WebStationPart {
    // Web Station names the root as it was given, not resolved.
    let Some(service) = webstation::service_for_root(webroot) else { return WebStationPart::default() };
    let portal = webstation::portal_for_service(&service.id)
        .map(|p| json!({ "id": p.id, "fqdn": p.fqdn, "https": p.https, "hsts": p.hsts }))
        .unwrap_or(Value::Null);
    let php_profile = service.php_profile_uuid.as_deref().and_then(webstation::php_profile).unwrap_or(Value::Null);
    WebStationPart {
        service: json!({
            "id": service.id,
            "root": service.root,
            "backend": service.backend_name,
            "php_profile": service.php_profile_name,
            "connect_timeout": service.connect_timeout,
            "read_timeout": service.read_timeout,
            "send_timeout": service.send_timeout,
        }),
        portal,
        php_profile,
    }
}

/// How a container installation is reached: the reverse proxy rule that
/// leads to its port.
fn proxy_part(project: &str) -> WebStationPart {
    let port = project_files(project).get("compose.yaml").and_then(|c| movepkg::compose_app_port(c));
    WebStationPart {
        service: json!({ "backend": "container" }),
        portal: port.and_then(webstation::reverse_proxy_to).unwrap_or(Value::Null),
        php_profile: Value::Null,
    }
}

/// The manager's project files, if `project` carries its marker.
fn project_files(project: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if project.is_empty() {
        return out;
    }
    let Ok(real) = std::fs::canonicalize(project) else { return out };
    if !real.join(files::PROJECT_MARKER).is_file() {
        return out;
    }
    let p = project.to_string();
    for (rel, file) in [
        ("compose.yaml", ManagedFile::Compose { project: p.clone() }),
        (".env", ManagedFile::ComposeEnv { project: p.clone() }),
        ("conf/mariadb.cnf", ManagedFile::MariadbCnf { project: p.clone() }),
        ("conf/redis.conf", ManagedFile::RedisConf { project: p.clone() }),
    ] {
        if let Ok(t) = files::target(&file) {
            let text = files::read_nofollow(&t.path);
            if !text.is_empty() {
                out.insert(rel.to_string(), text);
            }
        }
    }
    out
}

fn blocks() -> BTreeMap<String, String> {
    [
        ("apache_user_conf", BlockFile::ApacheUserConf),
        ("sysctl", BlockFile::Sysctl),
        ("mariadb10_cnf", BlockFile::Mariadb10Cnf),
        ("redis_package_conf", BlockFile::RedisPackageConf),
    ]
    .into_iter()
    .filter_map(|(name, f)| {
        let text = files::read_block_raw(f);
        (!text.trim().is_empty()).then(|| (name.to_string(), text))
    })
    .collect()
}

fn cron_tasks(i: &InstanceRef) -> Vec<Value> {
    tasks::all()
        .into_iter()
        .filter(|t| tasks::runs_cron_of(&t.command, i))
        .map(|t| json!({ "name": t.name, "enabled": t.enabled, "command": t.command, "interval_minutes": t.interval_minutes }))
        .collect()
}

fn apps(i: &InstanceRef) -> Value {
    let out = observe::occ(i, &["app:list".to_string(), "--output=json".to_string()], 300);
    let text = out.stdout.trim();
    text.find('{').and_then(|start| serde_json::from_str(&text[start..]).ok()).unwrap_or(Value::Null)
}

fn group_administrators() -> u32 {
    sys::group("administrators").unwrap_or(101)
}

/// Everything [`export`] needs besides the files on disk.
pub struct ExportRequest<'a> {
    pub instance: &'a InstanceRef,
    pub target_dir: &'a str,
    pub passphrase: &'a str,
    /// Public key instead of the passphrase; empty without one.
    pub recipient: &'a str,
    pub kind: PackageKind,
    pub project: &'a str,
    pub profile: Option<ncm_api::Profile>,
}

/// Writes a move package and answers its folder, manifest and counts.
pub fn export(r: &ExportRequest<'_>) -> Result<Value, String> {
    let i = r.instance;
    let lock = if r.recipient.is_empty() {
        Lock::Passphrase(r.passphrase)
    } else {
        Lock::Recipient(parse_recipient(r.recipient).ok_or("backup-key-invalid")?)
    };
    let nc = installation(i)?;
    if nc.version.is_empty() || nc.data.is_empty() {
        return Err("nextcloud-config".into());
    }
    let place = place(i, &nc)?;
    let (webroot, data) = (place.webroot.clone(), place.data.clone());
    let target = std::fs::canonicalize(r.target_dir).map_err(|e| format!("target-missing: {e}"))?.to_string_lossy().into_owned();
    let inside = ncm_core::validate::is_inside;
    if !ncm_core::validate::valid_managed_path(&target) || inside(&target, &webroot) || inside(&target, &data) {
        return Err("path-refused".into());
    }
    let parent = safe_fs::open_dir_nofollow(Path::new(&target)).map_err(|e| format!("target: {e}"))?;
    // The final state: no one writes while the package is made, and the
    // background jobs stop for good on this NAS.
    let mut stopped = Vec::new();
    if r.kind == PackageKind::Final {
        let on = observe::occ(i, &["maintenance:mode".to_string(), "--on".to_string()], 300);
        if !on.ok() {
            return Err(format!("maintenance-failed: {}", ncm_core::secrets::mask_and_shorten(&files::mask(&on.text()), 300)));
        }
        stopped = tasks::set_cron(i, false)?;
    }
    let undo = |stopped: &[String]| {
        if r.kind == PackageKind::Final {
            let _ = observe::occ(i, &["maintenance:mode".to_string(), "--off".to_string()], 300);
            if !stopped.is_empty() {
                let _ = tasks::set_cron(i, true);
            }
        }
    };
    let name = movepkg::dir_name(ncm_core::now());
    if let Err(e) = rustix::fs::mkdirat(&parent, name.as_str(), Mode::from_raw_mode(0o700)) {
        undo(&stopped);
        return Err(format!("move-package-exists: {e}"));
    }
    let result = (|| {
        let dir: OwnedFd = rustix::fs::openat(
            &parent,
            name.as_str(),
            rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::DIRECTORY | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| e.to_string())?;
        let owner = (0, group_administrators());
        let t = Target { dir: dir.as_fd(), lock, log_n: WORK_FACTOR, owner: Some(owner) };
        let counts = write_package(r, &t, &place, &nc)?;
        safe_fs::set_owner_mode(dir.as_fd(), Some(owner), 0o750).map_err(|e| e.to_string())?;
        Ok(counts)
    })();
    match result {
        Ok((program, inv)) => {
            let dir = format!("{target}/{name}");
            let info = info(&dir)?;
            // Said here, not by the agent: nobody makes a package unnoticed.
            let called = r.profile.as_ref().map(|p| p.hostname.clone()).filter(|h| !h.is_empty()).unwrap_or_else(|| i.path.clone());
            let event = if r.recipient.is_empty() { notify::Event::PackageMade } else { notify::Event::BackupMade };
            let notified = notify::send(event, &called, &dir);
            Ok(json!({
                "notified": notified,
                "dir": dir,
                "name": name,
                "manifest": info["manifest"],
                "complete": info["complete"],
                "program": { "files": program.files, "bytes": program.bytes, "links": program.links, "skipped": program.skipped },
                "inventory": inv,
                "stopped_tasks": stopped,
            }))
        }
        Err(e) => {
            let _ = safe_fs::remove_tree_at(parent.as_fd(), &std::ffi::CString::new(name).unwrap_or_default(), 0);
            // A final state that failed gives the installation back.
            undo(&stopped);
            Err(e)
        }
    }
}

fn write_package(
    r: &ExportRequest<'_>,
    t: &Target<'_>,
    place: &Place,
    nc: &Installation,
) -> Result<(ProgramCount, movepkg::InventorySummary), String> {
    let i = r.instance;
    let (webroot, data) = (place.webroot.as_str(), place.data.as_str());
    let root = safe_fs::open_dir_nofollow(Path::new(webroot)).map_err(|e| e.to_string())?;
    let data_fd = safe_fs::open_dir_nofollow(Path::new(data)).map_err(|e| format!("data: {e}"))?;
    let data_id = rustix::fs::fstat(&data_fd).ok().map(|st| safe_fs::file_id(&st));
    let (program, program_part) = encrypt_part(t, movepkg::PROGRAM, |out| write_program(root.as_fd(), data_id, out))?;
    let (db_version, db_part) = encrypt_part(t, movepkg::DATABASE, |out| write_dump(i, out))?;
    let (inv, inv_part) = encrypt_part(t, movepkg::INVENTORY, |out| {
        let inv = inventory(data_fd.as_fd())?;
        serde_json::to_writer(out, &inv).map_err(|e| e.to_string())?;
        Ok(inv)
    })?;
    if !inv.marker {
        return Err("data-no-marker".into());
    }
    let mut manifest = Manifest {
        format: movepkg::FORMAT,
        id: hex::encode(&Sha256::digest(format!("{}{}", ncm_core::now(), crate::auth::random_token(16)).as_bytes())[..8]),
        kind: r.kind,
        created_at: ncm_core::now(),
        manager_version: env!("CARGO_PKG_VERSION").into(),
        runtime: i.kind,
        nextcloud_version: nc.version.clone(),
        php_version: if i.php.is_empty() { nc.php.clone() } else { i.php.clone() },
        database: nc.db_kind.clone(),
        database_version: db_version,
        dsm_version: facts::facts().dsm_version,
        architecture: std::env::consts::ARCH.into(),
        public_key: !r.recipient.is_empty(),
        files: Vec::new(),
    };
    let secrets: BTreeMap<String, String> =
        ncm_core::config::secret::ALL.iter().filter_map(|n| files::secret(n).map(|v| ((*n).to_string(), v))).collect();
    let native = i.kind == InstanceKind::Native;
    let mut profile = r.profile.clone();
    if let (Some(p), Some(d)) = (&mut profile, &place.docker) {
        // Where the folders really are, whatever the stored target says.
        p.paths.project = i.path.clone();
        p.paths.webroot.clone_from(&d.webroot);
        p.paths.data.clone_from(&d.data);
        p.paths.database.clone_from(&d.database);
        p.paths.backups.clone_from(&d.backups);
    }
    let php_cli_ini = files::target(&ManagedFile::PhpCliIni { php: i.php.clone() })
        .ok()
        // With what the user's own ini files add: they stay on this NAS.
        .map(|t| ncm_core::config::cli_ini::for_move(&files::read_nofollow(&t.path), &super::observe::php_cli_files(&i.php)))
        .filter(|s| native && !s.is_empty());
    let contents = Contents {
        manifest: manifest.clone(),
        profile,
        config_files: config_files(root.as_fd())?,
        secrets,
        web_station: if native { web_station_part(&i.path) } else { proxy_part(&i.path) },
        project_files: project_files(if native { r.project } else { &i.path }),
        php_cli_ini,
        blocks: blocks(),
        cron_tasks: cron_tasks(i),
        apps: apps(i),
    };
    let ((), config_part) = encrypt_part(t, movepkg::CONFIG, |out| serde_json::to_writer(out, &contents).map_err(|e| e.to_string()))?;
    manifest.files = vec![config_part, program_part, db_part, inv_part];
    let text = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    let mut file = create(t, movepkg::MANIFEST)?;
    file.write_all(&text).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    Ok((program, inv.summary()))
}

pub(crate) fn open_package(dir: &str) -> Result<OwnedFd, String> {
    let real = std::fs::canonicalize(dir).map_err(|_| "move-package-missing".to_string())?;
    if !movepkg::valid_package_dir(&real.to_string_lossy()) {
        return Err("path-refused".into());
    }
    safe_fs::open_dir_nofollow(&real).map_err(|e| e.to_string())
}

pub(crate) fn read_manifest(dir: BorrowedFd<'_>) -> Result<Manifest, String> {
    let file = safe_fs::open_beneath(dir, movepkg::MANIFEST).map_err(|_| "move-manifest-missing".to_string())?;
    let mut text = String::new();
    file.take(1 << 20).read_to_string(&mut text).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|_| "move-manifest-invalid".to_string())
}

/// The manifest of a package and whether every part has its size.
pub fn info(dir: &str) -> Result<Value, String> {
    let fd = open_package(dir)?;
    let size = |name: &str| {
        rustix::fs::statat(&fd, name, AtFlags::SYMLINK_NOFOLLOW)
            .ok()
            .filter(|st| rustix::fs::FileType::from_raw_mode(st.st_mode) == rustix::fs::FileType::RegularFile)
            .map(|st| size_of(&st))
    };
    // Sizes of the files there, also while a package is still being fetched.
    let sizes: BTreeMap<String, u64> = std::iter::once(movepkg::MANIFEST)
        .chain(movepkg::PARTS.iter().copied())
        .filter_map(|n| size(n).map(|s| (n.to_string(), s)))
        .collect();
    let Ok(manifest) = read_manifest(fd.as_fd()) else {
        return Ok(json!({ "manifest": null, "complete": false, "problem": "move-manifest-missing", "sizes": sizes }));
    };
    let problem = movepkg::manifest_problem(&manifest);
    let complete = problem.is_none() && manifest.files.iter().all(|f| size(&f.name) == Some(f.size));
    Ok(json!({ "manifest": manifest, "complete": complete, "problem": problem, "sizes": sizes }))
}

/// Appends a piece to a file of a package folder that is being fetched
/// (the folder is made below an existing folder if it is missing). The
/// file must have exactly `offset` bytes, so nothing is written over.
pub fn write_chunk(dir: &str, file: &str, offset: u64, data: &str) -> Result<Value, String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "move-data".to_string())?;
    if bytes.is_empty() || bytes.len() as u64 > movepkg::MAX_WRITE || !movepkg::package_file(file) {
        return Err("move-data".into());
    }
    let path = Path::new(dir);
    let name = path.file_name().and_then(OsStr::to_str).ok_or("path-refused")?;
    let parent = std::fs::canonicalize(path.parent().ok_or("path-refused")?).map_err(|e| format!("target-missing: {e}"))?;
    let real = format!("{}/{name}", parent.to_string_lossy());
    if !movepkg::valid_package_dir(&real) {
        return Err("path-refused".into());
    }
    let parent_fd = safe_fs::open_dir_nofollow(&parent).map_err(|e| e.to_string())?;
    let owner = (0, group_administrators());
    let dir_fd = ensure_package_dir(parent_fd.as_fd(), name, Some(owner))?;
    let size = append_at(dir_fd.as_fd(), file, offset, &bytes, Some(owner))?;
    Ok(json!({ "size": size }))
}

fn ensure_package_dir(parent: BorrowedFd<'_>, name: &str, owner: Option<(u32, u32)>) -> Result<OwnedFd, String> {
    let created = match rustix::fs::mkdirat(parent, name, Mode::from_raw_mode(0o750)) {
        Ok(()) => true,
        Err(rustix::io::Errno::EXIST) => false,
        Err(e) => return Err(e.to_string()),
    };
    let fd = rustix::fs::openat(
        parent,
        name,
        rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::DIRECTORY | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| format!("path-refused: {e}"))?;
    if created {
        safe_fs::set_owner_mode(fd.as_fd(), owner, 0o750).map_err(|e| e.to_string())?;
    }
    Ok(fd)
}

fn append_at(dir: BorrowedFd<'_>, file: &str, offset: u64, bytes: &[u8], owner: Option<(u32, u32)>) -> Result<u64, String> {
    use rustix::fs::OFlags;
    let fd =
        rustix::fs::openat(dir, file, OFlags::WRONLY | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::from_raw_mode(0o640))
            .map_err(|e| format!("path-refused: {e}"))?;
    let st = rustix::fs::fstat(&fd).map_err(|e| e.to_string())?;
    if rustix::fs::FileType::from_raw_mode(st.st_mode) != rustix::fs::FileType::RegularFile || st.st_nlink > 1 {
        return Err("path-refused".into());
    }
    let current = size_of(&st);
    if current != offset {
        return Err(format!("move-offset: {current}"));
    }
    if current == 0 {
        safe_fs::set_owner_mode(fd.as_fd(), owner, 0o640).map_err(|e| e.to_string())?;
    }
    let mut f = std::fs::File::from(fd);
    use std::io::{Seek, SeekFrom};
    f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    f.write_all(bytes).map_err(|e| e.to_string())?;
    f.sync_data().map_err(|e| e.to_string())?;
    Ok(offset + bytes.len() as u64)
}

/// Size and SHA-256 of the bytes read so far, shared with the reader.
#[derive(Clone, Default)]
pub(crate) struct Tally(std::sync::Arc<std::sync::Mutex<(Sha256, u64)>>);

impl Tally {
    fn matches(&self, part: &PartFile) -> bool {
        let guard = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.1 == part.size && hex::encode(guard.0.clone().finalize()) == part.sha256
    }
}

/// Counts and hashes what goes through.
struct HashRead<R: Read> {
    inner: R,
    tally: Tally,
}

impl<R: Read> Read for HashRead<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let mut guard = self.tally.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.0.update(&buf[..n]);
        guard.1 += n as u64;
        Ok(n)
    }
}

pub(crate) fn open_part(dir: BorrowedFd<'_>, part: &PartFile, passphrase: &str) -> Result<(Box<dyn Read>, Tally), String> {
    let file = safe_fs::open_beneath(dir, &part.name).map_err(|e| format!("move-part-missing: {}: {e}", part.name))?;
    let tally = Tally::default();
    let reader = decrypt_part(HashRead { inner: file, tally: tally.clone() }, passphrase)?;
    Ok((Box::new(reader), tally))
}

pub(crate) fn finish_part(mut reader: impl Read, tally: &Tally, part: &PartFile) -> Result<(), String> {
    io::copy(&mut reader, &mut io::sink()).map_err(|e| format!("move-part-damaged: {}: {e}", part.name))?;
    if tally.matches(part) { Ok(()) } else { Err(format!("move-part-changed: {}", part.name)) }
}

/// What the program archive holds, by the rules the import applies.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveCount {
    pub files: u64,
    pub bytes: u64,
    pub links: u64,
    pub refused: u64,
}

/// Goes through a program archive and counts what the import would take
/// and refuse; the reader is read to its end.
pub fn check_program<R: Read>(reader: R) -> Result<(ArchiveCount, R), String> {
    let mut count = ArchiveCount::default();
    let mut archive = tar::Archive::new(reader);
    for entry in archive.entries().map_err(|e| format!("move-part-damaged: {e}"))? {
        let entry = entry.map_err(|e| format!("move-part-damaged: {e}"))?;
        let path = entry.path().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
        let kind = entry.header().entry_type();
        let ok = match kind {
            tar::EntryType::Regular => movepkg::program_entry(&path, false),
            tar::EntryType::Directory => movepkg::program_entry(path.trim_end_matches('/'), true),
            tar::EntryType::Symlink => {
                let target = entry.link_name().ok().flatten().map(|t| t.to_string_lossy().into_owned()).unwrap_or_default();
                movepkg::program_entry(&path, false) && movepkg::link_inside(&path, &target)
            }
            _ => false,
        };
        if !ok {
            count.refused += 1;
        } else if kind == tar::EntryType::Regular {
            count.files += 1;
            count.bytes += entry.header().size().unwrap_or(0);
        } else if kind == tar::EntryType::Symlink {
            count.links += 1;
        }
    }
    Ok((count, archive.into_inner()))
}

/// Opens every part, checks size, checksum and content, and answers what
/// the package holds without any secret value.
pub fn inspect_dir(dir: BorrowedFd<'_>, passphrase: &str) -> Result<ncm_api::MoveInspection, String> {
    let manifest = read_manifest(dir)?;
    if let Some(problem) = movepkg::manifest_problem(&manifest) {
        return Err(problem.into());
    }
    let part = |name: &str| manifest.files.iter().find(|f| f.name == name).cloned().ok_or_else(|| "move-parts".to_string());
    // The configuration first: a wrong passphrase fails here.
    let config_part = part(movepkg::CONFIG)?;
    let (mut reader, tally) = open_part(dir, &config_part, passphrase)?;
    let mut text = Vec::new();
    reader.by_ref().take(64 << 20).read_to_end(&mut text).map_err(|e| format!("move-part-damaged: {e}"))?;
    finish_part(reader, &tally, &config_part)?;
    let contents: Contents = serde_json::from_slice(&text).map_err(|e| format!("move-part-damaged: config: {e}"))?;
    drop(text);
    if contents.manifest != manifest.core() {
        return Err("move-manifest-changed".into());
    }
    let inv_part = part(movepkg::INVENTORY)?;
    let (mut reader, tally) = open_part(dir, &inv_part, passphrase)?;
    let mut text = Vec::new();
    reader.by_ref().take(256 << 20).read_to_end(&mut text).map_err(|e| format!("move-part-damaged: {e}"))?;
    finish_part(reader, &tally, &inv_part)?;
    let inventory: Inventory = serde_json::from_slice(&text).map_err(|e| format!("move-part-damaged: inventory: {e}"))?;
    let program_part = part(movepkg::PROGRAM)?;
    let (reader, tally) = open_part(dir, &program_part, passphrase)?;
    let (program, rest) = check_program(reader)?;
    finish_part(rest, &tally, &program_part)?;
    let db_part = part(movepkg::DATABASE)?;
    let (mut reader, tally) = open_part(dir, &db_part, passphrase)?;
    let database_bytes = io::copy(&mut reader, &mut io::sink()).map_err(|e| format!("move-part-damaged: {e}"))?;
    finish_part(reader, &tally, &db_part)?;
    Ok(summary(&manifest, &contents, &inventory, program, database_bytes))
}

/// The data folder on the NAS: containers see it under another path.
pub(crate) fn data_folder(c: &Contents) -> String {
    match &c.profile {
        Some(p) if p.runtime.kind == ncm_api::RuntimeKind::Docker => p.paths.data.clone(),
        _ => movepkg::php_config_string(c.config_files.get("config.php").map_or("", String::as_str), "datadirectory").unwrap_or_default(),
    }
}

fn summary(m: &Manifest, c: &Contents, inv: &Inventory, program: ArchiveCount, database_bytes: u64) -> ncm_api::MoveInspection {
    let config = c.config_files.get("config.php").map_or("", String::as_str);
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    let service = &c.web_station.service;
    let portal = &c.web_station.portal;
    let hostname = c
        .profile
        .as_ref()
        .map(|p| p.hostname.clone())
        .filter(|h| !h.is_empty())
        .or_else(|| Some(s(portal, "fqdn")).filter(|h| !h.is_empty()))
        .unwrap_or_else(|| movepkg::url_host(&movepkg::php_config_string(config, "overwrite.cli.url").unwrap_or_default()));
    let webroot = c.profile.as_ref().map(|p| p.paths.webroot.clone()).filter(|w| !w.is_empty()).unwrap_or_else(|| s(service, "root"));
    let project =
        if c.project_files.is_empty() { String::new() } else { c.profile.as_ref().map(|p| p.paths.project.clone()).unwrap_or_default() };
    let apps = ["enabled", "disabled"].iter().filter_map(|k| c.apps.get(*k).and_then(Value::as_object)).map(|o| o.len() as u64).sum();
    let sum = inv.summary();
    ncm_api::MoveInspection {
        kind: if m.kind == PackageKind::Final { "final" } else { "trial" }.into(),
        created_at: m.created_at,
        manager_version: m.manager_version.clone(),
        nextcloud_version: m.nextcloud_version.clone(),
        php_version: m.php_version.clone(),
        database: m.database.clone(),
        database_version: m.database_version.clone(),
        dsm_version: m.dsm_version.clone(),
        architecture: m.architecture.clone(),
        size: m.size(),
        hostname,
        webroot,
        data: data_folder(c),
        project,
        backend: s(service, "backend"),
        app_port: c.project_files.get("compose.yaml").and_then(|t| movepkg::compose_app_port(t)).unwrap_or(0),
        php_profile: s(service, "php_profile"),
        hsts: portal.get("hsts").and_then(Value::as_bool).unwrap_or(false),
        trusted_domains: movepkg::php_config_list(config, "trusted_domains"),
        secrets: c.secrets.keys().cloned().collect(),
        config_files: c.config_files.keys().cloned().collect(),
        project_files: c.project_files.keys().cloned().collect(),
        blocks: c.blocks.keys().cloned().collect(),
        cron_tasks: c.cron_tasks.iter().map(|t| s(t, "name")).collect(),
        apps,
        program_files: program.files,
        program_bytes: program.bytes,
        program_links: program.links,
        program_refused: program.refused,
        database_bytes,
        data_folders: sum.folders,
        data_files: sum.files,
        data_bytes: sum.bytes,
        data_marker: sum.marker,
        checks: Vec::new(),
        profile: c.profile.clone().map(Box::new),
    }
}

/// Checks a package folder (see [`inspect_dir`]).
pub fn inspect(dir: &str, passphrase: &str) -> Result<Value, String> {
    let fd = open_package(dir)?;
    serde_json::to_value(inspect_dir(fd.as_fd(), passphrase)?).map_err(|e| e.to_string())
}

/// A piece of a package file, base64.
pub fn read_chunk(dir: &str, file: &str, offset: u64, length: u64) -> Result<Value, String> {
    use base64::Engine;
    use std::io::{Seek, SeekFrom};
    if !movepkg::package_file(file) || length > movepkg::MAX_CHUNK {
        return Err("path-refused".into());
    }
    let fd = open_package(dir)?;
    let mut f = safe_fs::open_beneath(fd.as_fd(), file).map_err(|_| "move-part-missing".to_string())?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    if offset > size {
        return Err("move-offset".into());
    }
    f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    f.take(length).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let end = offset + buf.len() as u64;
    Ok(json!({
        "file": file,
        "offset": offset,
        "size": size,
        "data": base64::engine::general_purpose::STANDARD.encode(&buf),
        "eof": end >= size,
    }))
}

/// Removes a package: its known files, then the folder if it is empty.
pub fn delete(dir: &str) -> Result<Value, String> {
    let fd = open_package(dir)?;
    // Only a folder with a manifest is a package of the manager.
    read_manifest(fd.as_fd())?;
    for name in movepkg::PARTS.iter().chain(std::iter::once(&movepkg::MANIFEST)) {
        match rustix::fs::unlinkat(&fd, *name, AtFlags::empty()) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => {}
            Err(e) => return Err(format!("{name}: {e}")),
        }
    }
    drop(fd);
    let real = std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let parent = real.parent().ok_or("path-refused")?;
    let name = real.file_name().ok_or("path-refused")?;
    let parent_fd = safe_fs::open_dir_nofollow(parent).map_err(|e| e.to_string())?;
    rustix::fs::unlinkat(&parent_fd, name, AtFlags::REMOVEDIR).map_err(|_| "move-package-not-empty".to_string())?;
    Ok(json!({ "removed": true }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target<'a>(dir: &'a OwnedFd, pass: &'a str) -> Target<'a> {
        Target { dir: dir.as_fd(), lock: Lock::Passphrase(pass), log_n: 10, owner: None }
    }

    #[test]
    fn parts_open_only_with_the_passphrase() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = safe_fs::open_dir_nofollow(tmp.path()).unwrap();
        let pass = "correct horse battery staple";
        let ((), part) =
            encrypt_part(&target(&dir, pass), "x.age", |out| out.write_all(b"secret text").map_err(|e| e.to_string())).unwrap();
        let bytes = std::fs::read(tmp.path().join("x.age")).unwrap();
        assert_eq!(part.size, bytes.len() as u64);
        assert_eq!(part.sha256, hex::encode(Sha256::digest(&bytes)));
        assert!(!bytes.windows(6).any(|w| w == b"secret"));
        let mut clear = String::new();
        decrypt_part(std::fs::File::open(tmp.path().join("x.age")).unwrap(), pass).unwrap().read_to_string(&mut clear).unwrap();
        assert_eq!(clear, "secret text");
        let wrong = decrypt_part(std::fs::File::open(tmp.path().join("x.age")).unwrap(), "another long passphrase");
        assert!(wrong.is_err());
        // A part is never written over.
        assert!(encrypt_part(&target(&dir, pass), "x.age", |_| Ok(())).is_err());
    }

    #[test]
    fn parts_for_a_public_key_open_only_with_its_secret_key() {
        let dir = tempfile::tempdir().unwrap();
        let fd = safe_fs::open_dir_nofollow(dir.path()).unwrap();
        let (secret, public) = new_key();
        assert!(secret.starts_with(ncm_core::movepkg::SECRET_KEY_PREFIX) && ncm_core::movepkg::valid_passphrase(&secret));
        assert!(ncm_core::movepkg::recipient_form(&public), "{public}");
        // One wrong letter breaks the checksum.
        let last = if public.ends_with('q') { "p" } else { "q" };
        assert!(parse_recipient(&format!("{}{last}", &public[..public.len() - 1])).is_none());
        let t = Target { dir: fd.as_fd(), lock: Lock::Recipient(parse_recipient(&public).unwrap()), log_n: 10, owner: None };
        encrypt_part(&t, movepkg::CONFIG, |w| w.write_all(b"secret content").map_err(|e| e.to_string())).unwrap();
        let bytes = std::fs::read(dir.path().join(movepkg::CONFIG)).unwrap();
        assert!(!bytes.windows(6).any(|w| w == b"secret"));
        let mut text = String::new();
        decrypt_part(bytes.as_slice(), &secret).unwrap().read_to_string(&mut text).unwrap();
        assert_eq!(text, "secret content");
        for wrong in [new_key().0.as_str(), public.as_str(), "a passphrase of some length", "AGE-SECRET-KEY-PQ-1broken-text"] {
            assert!(decrypt_part(bytes.as_slice(), wrong).err().is_some_and(|e| e.starts_with("move-passphrase")), "{wrong}");
        }
    }

    #[test]
    fn program_leaves_out_config_data_and_links() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for d in ["config", "apps/files", "data/alice", "@eaDir"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("index.php"), "<?php").unwrap();
        std::fs::write(root.join("apps/files/info.xml"), "<info/>").unwrap();
        std::fs::write(root.join("config/config.php"), "<?php $CONFIG=['secret'=>'s'];").unwrap();
        std::fs::write(root.join("config/s3.config.php"), "<?php").unwrap();
        std::fs::write(root.join("config/.htaccess"), "deny").unwrap();
        std::fs::write(root.join("data/alice/a.txt"), "private").unwrap();
        std::fs::write(root.join("@eaDir/x"), "index").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", root.join("passwd")).unwrap();
        std::os::unix::fs::symlink("info.xml", root.join("apps/files/info.license")).unwrap();
        std::os::unix::fs::symlink("../../../x", root.join("apps/files/out")).unwrap();
        let fd = safe_fs::open_dir_nofollow(root).unwrap();
        let data_id = Some(safe_fs::file_id(&rustix::fs::stat(root.join("data")).unwrap()));
        let mut out = Vec::new();
        let count = write_program(fd.as_fd(), data_id, &mut out).unwrap();
        assert_eq!(count, ProgramCount { files: 3, bytes: 5 + 7 + 4, links: 1, skipped: 2 });
        let mut archive = tar::Archive::new(out.as_slice());
        let mut names: Vec<String> =
            archive.entries().unwrap().map(|e| e.unwrap().path().unwrap().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(
            names,
            ["apps/", "apps/files/", "apps/files/info.license", "apps/files/info.xml", "config/", "config/.htaccess", "index.php"]
        );
    }

    #[test]
    fn inventory_counts_per_folder_and_samples() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("alice/files")).unwrap();
        std::fs::create_dir_all(root.join("appdata_x/preview")).unwrap();
        std::fs::create_dir_all(root.join("empty")).unwrap();
        std::fs::create_dir_all(root.join("@eaDir/x")).unwrap();
        std::fs::write(root.join("@eaDir/x/y"), "index").unwrap();
        std::fs::write(root.join(".ncdata"), "# Nextcloud data directory").unwrap();
        std::fs::write(root.join("alice/files/a.txt"), "aaa").unwrap();
        std::fs::write(root.join("alice/files/b.txt"), "bb").unwrap();
        std::fs::write(root.join("appdata_x/preview/p"), "p").unwrap();
        let fd = safe_fs::open_dir_nofollow(root).unwrap();
        let inv = inventory(fd.as_fd()).unwrap();
        assert!(inv.marker);
        assert!(!inv.folders.iter().any(|f| f.name == "@eaDir"));
        let by: BTreeMap<&str, (u64, u64)> = inv.folders.iter().map(|f| (f.name.as_str(), (f.files, f.bytes))).collect();
        assert_eq!(by[""], (1, 26));
        assert_eq!(by["alice"], (2, 5));
        assert_eq!(by["appdata_x"], (1, 1));
        assert_eq!(by["empty"], (0, 0));
        assert_eq!(inv.samples.len(), 4);
        let a = inv.samples.iter().find(|s| s.path == "alice/files/a.txt").unwrap();
        assert_eq!(a.sha256, hex::encode(Sha256::digest(b"aaa")));
    }

    /// A small package written the way the export writes one.
    fn small_package(dir: &OwnedFd, pass: &str, tamper: bool) -> Manifest {
        let t = target(dir, pass);
        let src = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(src.path().join("apps/x")).unwrap();
        std::fs::write(src.path().join("index.php"), "<?php").unwrap();
        std::fs::write(src.path().join("apps/x/a.js.license"), "MIT").unwrap();
        std::os::unix::fs::symlink("a.js.license", src.path().join("apps/x/a.js.map.license")).unwrap();
        let src_fd = safe_fs::open_dir_nofollow(src.path()).unwrap();
        let (_, program) = encrypt_part(&t, movepkg::PROGRAM, |out| {
            if tamper {
                // An entry the import refuses, written past the export's rules.
                let mut h = tar::Header::new_gnu();
                h.set_entry_type(tar::EntryType::Symlink);
                h.set_size(0);
                h.set_path("apps/evil").map_err(|e| e.to_string())?;
                h.set_link_name("/etc/shadow").map_err(|e| e.to_string())?;
                h.set_cksum();
                out.write_all(h.as_bytes()).map_err(|e| e.to_string())?;
            }
            write_program(src_fd.as_fd(), None, out)
        })
        .unwrap();
        let (_, db) = encrypt_part(&t, movepkg::DATABASE, |out| {
            out.write_all(b"-- Server version\t11.8.9-MariaDB\nCREATE TABLE x;\n").map_err(|e| e.to_string())
        })
        .unwrap();
        let inv = Inventory {
            folders: vec![FolderCount { name: "alice".into(), files: 2, bytes: 20, newest: 1 }],
            samples: Vec::new(),
            marker: true,
            skipped: 0,
        };
        let (_, inv_part) =
            encrypt_part(&t, movepkg::INVENTORY, |out| serde_json::to_writer(out, &inv).map_err(|e| e.to_string())).unwrap();
        let mut manifest = Manifest {
            format: movepkg::FORMAT,
            id: "x".into(),
            kind: PackageKind::Trial,
            created_at: 5,
            manager_version: "0.5.1".into(),
            runtime: InstanceKind::Native,
            nextcloud_version: "35.0.4".into(),
            php_version: "8.4".into(),
            database: "mysql".into(),
            database_version: "11.8.9-MariaDB".into(),
            dsm_version: "7.4".into(),
            architecture: "x86_64".into(),
            public_key: false,
            files: Vec::new(),
        };
        let contents = Contents {
            manifest: manifest.clone(),
            profile: None,
            config_files: [(
                "config.php".to_string(),
                "<?php $CONFIG = array ('secret' => 'very-secret-value', 'datadirectory' => '/volume2/data', 'overwrite.cli.url' => 'https://cloud.example.test', 'trusted_domains' => array (0 => 'cloud.example.test'));".to_string(),
            )]
            .into_iter()
            .collect(),
            secrets: [("db_password".to_string(), "db-secret-value".to_string())].into_iter().collect(),
            web_station: WebStationPart {
                service: json!({ "root": "/volume1/web/nextcloud", "backend": "apache", "php_profile": "NC" }),
                portal: json!({ "fqdn": "cloud.example.test", "hsts": true }),
                php_profile: json!({}),
            },
            project_files: BTreeMap::new(),
            php_cli_ini: None,
            blocks: BTreeMap::new(),
            cron_tasks: vec![json!({ "name": "Nextcloud cron" })],
            apps: json!({ "enabled": { "files": "1" }, "disabled": { "x": "1" } }),
        };
        let (_, config) =
            encrypt_part(&t, movepkg::CONFIG, |out| serde_json::to_writer(out, &contents).map_err(|e| e.to_string())).unwrap();
        manifest.files = vec![config, program, db, inv_part];
        let mut f = create(&t, movepkg::MANIFEST).unwrap();
        f.write_all(&serde_json::to_vec(&manifest).unwrap()).unwrap();
        manifest
    }

    #[test]
    fn inspection_opens_and_checks_every_part() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = safe_fs::open_dir_nofollow(tmp.path()).unwrap();
        let pass = "correct horse battery staple";
        small_package(&dir, pass, false);
        let i = inspect_dir(dir.as_fd(), pass).unwrap();
        assert_eq!((i.program_files, i.program_links, i.program_refused), (2, 1, 0));
        assert_eq!(
            (i.hostname.as_str(), i.webroot.as_str(), i.data.as_str()),
            ("cloud.example.test", "/volume1/web/nextcloud", "/volume2/data")
        );
        assert_eq!((i.backend.as_str(), i.hsts, i.apps), ("apache", true, 2));
        assert_eq!(i.trusted_domains, ["cloud.example.test"]);
        assert_eq!(i.secrets, ["db_password"]);
        assert_eq!(i.cron_tasks, ["Nextcloud cron"]);
        assert_eq!((i.data_files, i.data_bytes, i.data_marker), (2, 20, true));
        assert!(i.database_bytes > 20);
        let text = serde_json::to_string(&i).unwrap();
        assert!(!text.contains("very-secret-value") && !text.contains("db-secret-value"), "{text}");
        let wrong = inspect_dir(dir.as_fd(), "a wrong but long passphrase").unwrap_err();
        assert!(wrong.starts_with("move-passphrase"), "{wrong}");
    }

    #[test]
    fn inspection_finds_refused_entries_and_changed_parts() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = safe_fs::open_dir_nofollow(tmp.path()).unwrap();
        let pass = "correct horse battery staple";
        small_package(&dir, pass, true);
        assert_eq!(inspect_dir(dir.as_fd(), pass).unwrap().program_refused, 1);
        // A byte changed in the dump: age refuses it, or the checksum does.
        let path = tmp.path().join(movepkg::DATABASE);
        let mut bytes = std::fs::read(&path).unwrap();
        let last = bytes.len() - 5;
        bytes[last] ^= 0xff;
        std::fs::write(&path, bytes).unwrap();
        let err = inspect_dir(dir.as_fd(), pass).unwrap_err();
        assert!(err.starts_with("move-part-"), "{err}");
    }

    #[test]
    fn fetched_pieces_are_only_appended() {
        let tmp = tempfile::tempdir().unwrap();
        let parent = safe_fs::open_dir_nofollow(tmp.path()).unwrap();
        let dir = ensure_package_dir(parent.as_fd(), "ncm-move-1", None).unwrap();
        assert_eq!(append_at(dir.as_fd(), movepkg::CONFIG, 0, b"abc", None).unwrap(), 3);
        assert_eq!(append_at(dir.as_fd(), movepkg::CONFIG, 3, b"def", None).unwrap(), 6);
        // A repeated or skipped piece is refused and names the size there.
        assert_eq!(append_at(dir.as_fd(), movepkg::CONFIG, 0, b"xyz", None).unwrap_err(), "move-offset: 6");
        assert_eq!(append_at(dir.as_fd(), movepkg::CONFIG, 9, b"xyz", None).unwrap_err(), "move-offset: 6");
        assert_eq!(std::fs::read(tmp.path().join("ncm-move-1").join(movepkg::CONFIG)).unwrap(), b"abcdef");
        // A link in place of a part is not followed.
        std::os::unix::fs::symlink("/etc/passwd", tmp.path().join("ncm-move-1").join(movepkg::PROGRAM)).unwrap();
        assert!(append_at(dir.as_fd(), movepkg::PROGRAM, 0, b"x", None).is_err());
        // The folder exists now and is taken again.
        assert!(ensure_package_dir(parent.as_fd(), "ncm-move-1", None).is_ok());
        std::os::unix::fs::symlink("/etc", tmp.path().join("ncm-move-2")).unwrap();
        assert!(ensure_package_dir(parent.as_fd(), "ncm-move-2", None).is_err());
    }

    #[test]
    fn chunks_are_read_in_pieces() {
        use base64::Engine;
        let tmp = tempfile::tempdir().unwrap();
        let dir = safe_fs::open_dir_nofollow(tmp.path()).unwrap();
        let t = target(&dir, "correct horse battery staple");
        let mut f = create(&t, movepkg::MANIFEST).unwrap();
        f.write_all(b"0123456789").unwrap();
        // read_chunk checks the folder name; the piece logic is the same.
        let mut file = safe_fs::open_beneath(dir.as_fd(), movepkg::MANIFEST).unwrap();
        let mut buf = Vec::new();
        std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(4)).unwrap();
        file.take(3).read_to_end(&mut buf).unwrap();
        assert_eq!(base64::engine::general_purpose::STANDARD.encode(&buf), base64::engine::general_purpose::STANDARD.encode(b"456"));
        assert!(read_chunk(tmp.path().to_str().unwrap(), movepkg::MANIFEST, 0, 3).is_err(), "not a package folder");
    }

    #[test]
    fn config_files_take_the_main_and_extra_files() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("config")).unwrap();
        std::fs::write(tmp.path().join("config/config.php"), "main").unwrap();
        std::fs::write(tmp.path().join("config/s3.config.php"), "extra").unwrap();
        std::fs::write(tmp.path().join("config/config.sample.php"), "sample").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", tmp.path().join("config/x.config.php")).unwrap();
        let fd = safe_fs::open_dir_nofollow(tmp.path()).unwrap();
        let files = config_files(fd.as_fd()).unwrap();
        assert_eq!(files.keys().collect::<Vec<_>>(), ["config.php", "s3.config.php"]);
        std::fs::remove_file(tmp.path().join("config/config.php")).unwrap();
        assert!(config_files(fd.as_fd()).is_err());
    }
}
