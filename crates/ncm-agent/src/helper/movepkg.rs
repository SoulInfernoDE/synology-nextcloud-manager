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

use super::{facts, files, observe, ops, sys, tasks, webstation};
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

/// Where and how the parts are written.
pub struct Target<'a> {
    pub dir: BorrowedFd<'a>,
    pub passphrase: &'a str,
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
    let mut recipient = age::scrypt::Recipient::new(SecretString::from(t.passphrase.to_owned()));
    recipient.set_work_factor(t.log_n);
    let encryptor = age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient)).map_err(|e| e.to_string())?;
    let mut stream = encryptor.wrap_output(counted).map_err(|e| e.to_string())?;
    let answer = fill(&mut stream)?;
    let mut counted = stream.finish().map_err(|e| format!("{name}: {e}"))?;
    counted.flush().map_err(|e| format!("{name}: {e}"))?;
    let Counted { inner, hasher, size } = counted;
    let file = inner.into_inner().map_err(|e| format!("{name}: {e}"))?;
    file.sync_all().map_err(|e| format!("{name}: {e}"))?;
    Ok((answer, PartFile { name: name.into(), size, sha256: hex::encode(hasher.finalize()) }))
}

/// Opens an encrypted part (for checks and, later, the import).
pub fn decrypt_part(file: std::fs::File, passphrase: &str) -> Result<impl Read, String> {
    let decryptor = age::Decryptor::new(io::BufReader::new(file)).map_err(|e| e.to_string())?;
    let mut identity = age::scrypt::Identity::new(SecretString::from(passphrase.to_owned()));
    identity.set_max_work_factor(WORK_FACTOR + 2);
    decryptor.decrypt(std::iter::once(&identity as &dyn age::Identity)).map_err(|e| format!("move-passphrase: {e}"))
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
    data: String,
    db_kind: String,
    version: String,
}

fn installation(i: &InstanceRef) -> Result<Installation, String> {
    let code = "$CONFIG=[];include 'config/config.php';include 'version.php';echo \"\\n@@NCM@@\".json_encode(['d'=>$CONFIG['datadirectory']??'','t'=>$CONFIG['dbtype']??'','v'=>$OC_VersionString??'']);";
    let out = observe::php_code(i, code, 60);
    let v: Value = out.stdout.split_once("@@NCM@@").and_then(|(_, j)| serde_json::from_str(j.trim()).ok()).ok_or("nextcloud-config")?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    Ok(Installation { data: s("d"), db_kind: s("t"), version: s("v") })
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

fn cron_tasks(webroot: &str) -> Vec<Value> {
    let needle = format!("{webroot}/cron.php");
    tasks::all()
        .into_iter()
        .filter(|t| t.command.contains(&needle))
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
    pub kind: PackageKind,
    pub project: &'a str,
    pub profile: Option<ncm_api::Profile>,
}

/// Writes a move package and answers its folder, manifest and counts.
pub fn export(r: &ExportRequest<'_>) -> Result<Value, String> {
    let i = r.instance;
    if i.kind != InstanceKind::Native {
        return Err("move-native-only".into());
    }
    let (webroot, _) = observe::native_target(&i.path)?;
    let nc = installation(i)?;
    if nc.version.is_empty() || nc.data.is_empty() {
        return Err("nextcloud-config".into());
    }
    let data = std::fs::canonicalize(&nc.data).map_err(|e| format!("data-missing: {e}"))?.to_string_lossy().into_owned();
    let target = std::fs::canonicalize(r.target_dir).map_err(|e| format!("target-missing: {e}"))?.to_string_lossy().into_owned();
    let inside = ncm_core::validate::is_inside;
    if !ncm_core::validate::valid_managed_path(&target) || inside(&target, &webroot) || inside(&target, &data) {
        return Err("path-refused".into());
    }
    let parent = safe_fs::open_dir_nofollow(Path::new(&target)).map_err(|e| format!("target: {e}"))?;
    let name = movepkg::dir_name(ncm_core::now());
    rustix::fs::mkdirat(&parent, name.as_str(), Mode::from_raw_mode(0o700)).map_err(|e| format!("move-package-exists: {e}"))?;
    let result = (|| {
        let dir: OwnedFd = rustix::fs::openat(
            &parent,
            name.as_str(),
            rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::DIRECTORY | rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| e.to_string())?;
        let owner = (0, group_administrators());
        let t = Target { dir: dir.as_fd(), passphrase: r.passphrase, log_n: WORK_FACTOR, owner: Some(owner) };
        let counts = write_package(r, &t, &webroot, &data, &nc)?;
        safe_fs::set_owner_mode(dir.as_fd(), Some(owner), 0o750).map_err(|e| e.to_string())?;
        Ok(counts)
    })();
    match result {
        Ok((program, inv)) => {
            let dir = format!("{target}/{name}");
            let info = info(&dir)?;
            Ok(json!({
                "dir": dir,
                "name": name,
                "manifest": info["manifest"],
                "complete": info["complete"],
                "program": { "files": program.files, "bytes": program.bytes, "links": program.links, "skipped": program.skipped },
                "inventory": inv,
            }))
        }
        Err(e) => {
            let _ = safe_fs::remove_tree_at(parent.as_fd(), &std::ffi::CString::new(name).unwrap_or_default(), 0);
            Err(e)
        }
    }
}

fn write_package(
    r: &ExportRequest<'_>,
    t: &Target<'_>,
    webroot: &str,
    data: &str,
    nc: &Installation,
) -> Result<(ProgramCount, movepkg::InventorySummary), String> {
    let i = r.instance;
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
        php_version: i.php.clone(),
        database: nc.db_kind.clone(),
        database_version: db_version,
        dsm_version: facts::facts().dsm_version,
        architecture: std::env::consts::ARCH.into(),
        files: Vec::new(),
    };
    let secrets: BTreeMap<String, String> =
        ncm_core::config::secret::ALL.iter().filter_map(|n| files::secret(n).map(|v| ((*n).to_string(), v))).collect();
    let php_cli_ini =
        files::target(&ManagedFile::PhpCliIni { php: i.php.clone() }).ok().map(|t| files::read_nofollow(&t.path)).filter(|s| !s.is_empty());
    let contents = Contents {
        manifest: manifest.clone(),
        profile: r.profile.clone(),
        config_files: config_files(root.as_fd())?,
        secrets,
        web_station: web_station_part(&i.path),
        project_files: project_files(r.project),
        php_cli_ini,
        blocks: blocks(),
        cron_tasks: cron_tasks(&i.path),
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

fn open_package(dir: &str) -> Result<OwnedFd, String> {
    let real = std::fs::canonicalize(dir).map_err(|_| "move-package-missing".to_string())?;
    if !movepkg::valid_package_dir(&real.to_string_lossy()) {
        return Err("path-refused".into());
    }
    safe_fs::open_dir_nofollow(&real).map_err(|e| e.to_string())
}

fn read_manifest(dir: BorrowedFd<'_>) -> Result<Manifest, String> {
    let file = safe_fs::open_beneath(dir, movepkg::MANIFEST).map_err(|_| "move-manifest-missing".to_string())?;
    let mut text = String::new();
    file.take(1 << 20).read_to_string(&mut text).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|_| "move-manifest-invalid".to_string())
}

/// The manifest of a package and whether every part has its size.
pub fn info(dir: &str) -> Result<Value, String> {
    let fd = open_package(dir)?;
    let manifest = read_manifest(fd.as_fd())?;
    let problem = movepkg::manifest_problem(&manifest);
    let complete = problem.is_none()
        && manifest.files.iter().all(|f| {
            rustix::fs::statat(&fd, f.name.as_str(), AtFlags::SYMLINK_NOFOLLOW).is_ok_and(|st| {
                rustix::fs::FileType::from_raw_mode(st.st_mode) == rustix::fs::FileType::RegularFile && size_of(&st) == f.size
            })
        });
    Ok(json!({ "manifest": manifest, "complete": complete, "problem": problem }))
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
        Target { dir: dir.as_fd(), passphrase: pass, log_n: 10, owner: None }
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
