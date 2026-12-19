//! Move packages: everything an installation needs to run on another NAS,
//! except its data folder.
//!
//! A package is a folder with a clear [`Manifest`] (versions, sizes and
//! checksums, no names, paths or secrets) and parts encrypted with age
//! (passphrase, scrypt). Only the root helper writes and reads the parts;
//! the agent sees the manifest and counts.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Version of the package format; a manager refuses newer ones.
pub const FORMAT: u32 = 1;

/// The clear manifest.
pub const MANIFEST: &str = "manifest.json";
/// Target, `config.php`, secrets, Web Station objects, the manager's files.
pub const CONFIG: &str = "config.age";
/// The program folder (webroot without `config.php` and data).
pub const PROGRAM: &str = "program.tar.age";
/// The database dump.
pub const DATABASE: &str = "database.sql.age";
/// Counts and sample checksums of the data folder.
pub const INVENTORY: &str = "inventory.age";
/// Encrypted parts in the order they are written.
pub const PARTS: &[&str] = &[CONFIG, PROGRAM, DATABASE, INVENTORY];

/// Prefix of a package folder's name.
pub const DIR_PREFIX: &str = "ncm-move-";

/// Shortest passphrase of the user's own.
pub const MIN_PASSPHRASE: usize = 20;
/// Longest passphrase.
pub const MAX_PASSPHRASE: usize = 256;

/// Files of the data folder whose checksum goes into the inventory.
pub const SAMPLES: usize = 200;
/// Largest file a sample may be (bigger files are only counted).
pub const SAMPLE_MAX_BYTES: u64 = 64 << 20;

/// Files that mark a Nextcloud data folder: `.ncdata` since Nextcloud 28,
/// `.ocdata` before.
pub const DATA_MARKERS: &[&str] = &[".ncdata", ".ocdata"];

/// Trial package (the installation keeps running) or final state (taken in
/// maintenance mode, for the switch).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageKind {
    Trial,
    Final,
}

/// One encrypted part as written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartFile {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

/// What the target NAS checks before it asks for the passphrase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    /// Random id of this package.
    pub id: String,
    pub kind: PackageKind,
    pub created_at: u64,
    pub manager_version: String,
    pub runtime: ncm_api::InstanceKind,
    pub nextcloud_version: String,
    pub php_version: String,
    /// `mysql` or `pgsql`, as in `config.php`.
    pub database: String,
    /// Server version from the dump's header, e.g. `11.8.9-MariaDB`.
    #[serde(default)]
    pub database_version: String,
    pub dsm_version: String,
    /// `x86_64`, `aarch64`, `arm`.
    pub architecture: String,
    /// The parts open with a secret key instead of a passphrase.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub public_key: bool,
    /// Empty in the copy inside [`CONFIG`] (it cannot hold its own checksum).
    #[serde(default)]
    pub files: Vec<PartFile>,
}

impl Manifest {
    /// The manifest without its file list, as the encrypted copy holds it.
    pub fn core(&self) -> Self {
        Self { files: Vec::new(), ..self.clone() }
    }

    /// Size of all parts.
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

/// Web Station objects as Web Station has them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WebStationPart {
    /// Service: root, backend, display name, timeouts.
    #[serde(default)]
    pub service: serde_json::Value,
    /// Portal: host name, HTTPS, HSTS.
    #[serde(default)]
    pub portal: serde_json::Value,
    /// The whole PHP profile, the user's own values included.
    #[serde(default)]
    pub php_profile: serde_json::Value,
}

/// Content of [`CONFIG`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contents {
    /// Copy of the manifest without the file list; must equal the clear one.
    pub manifest: Manifest,
    /// The stored target (with `kept`), if the installation is adopted.
    #[serde(default)]
    pub profile: Option<ncm_api::Profile>,
    /// `config/*.config.php` and `config/config.php`, by file name.
    pub config_files: BTreeMap<String, String>,
    /// The manager's stored secrets, by name.
    #[serde(default)]
    pub secrets: BTreeMap<String, String>,
    #[serde(default)]
    pub web_station: WebStationPart,
    /// The manager's project files (`compose.yaml`, `.env`, `conf/…`), by
    /// path relative to the project folder.
    #[serde(default)]
    pub project_files: BTreeMap<String, String>,
    /// PHP's command line settings of the manager.
    #[serde(default)]
    pub php_cli_ini: Option<String>,
    /// The manager's blocks (`apache_user_conf`, `sysctl`, …), by file.
    #[serde(default)]
    pub blocks: BTreeMap<String, String>,
    /// DSM tasks that run the installation's `cron.php`.
    #[serde(default)]
    pub cron_tasks: Vec<serde_json::Value>,
    /// `occ app:list --output=json`.
    #[serde(default)]
    pub apps: serde_json::Value,
}

/// Counts of one folder at the top of the data folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderCount {
    /// Name below the data folder; empty for files right in it.
    pub name: String,
    pub files: u64,
    pub bytes: u64,
    /// Newest modification time of a file in it.
    pub newest: i64,
}

/// A file whose checksum is compared on the target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    /// Path below the data folder.
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// Content of [`INVENTORY`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub folders: Vec<FolderCount>,
    pub samples: Vec<Sample>,
    /// Nextcloud's marker file (`.ncdata`, before Nextcloud 28 `.ocdata`)
    /// is in the data folder.
    pub marker: bool,
    /// Links and special files, not counted.
    pub skipped: u64,
}

impl Inventory {
    /// Counts without names, for the agent.
    pub fn summary(&self) -> InventorySummary {
        InventorySummary {
            folders: self.folders.len() as u64,
            files: self.folders.iter().map(|f| f.files).sum(),
            bytes: self.folders.iter().map(|f| f.bytes).sum(),
            samples: self.samples.len() as u64,
            marker: self.marker,
        }
    }
}

/// The inventory as the agent may see it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventorySummary {
    pub folders: u64,
    pub files: u64,
    pub bytes: u64,
    pub samples: u64,
    pub marker: bool,
}

/// The data folder here compared with a package's inventory, in counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataComparison {
    pub present: bool,
    pub marker: bool,
    pub folders_expected: u64,
    pub folders_missing: u64,
    pub folders_differ: u64,
    pub files_expected: u64,
    pub files_found: u64,
    pub bytes_expected: u64,
    pub bytes_found: u64,
    pub samples: u64,
    pub samples_differ: u64,
    /// Everything as in the package.
    pub matches: bool,
}

/// Compares a data folder with the inventory; `hash` gives the SHA-256 of a
/// sample path here (`None`: missing). Index folders are not compared.
pub fn compare_inventory(expected: &Inventory, found: &Inventory, hash: impl Fn(&str) -> Option<String>) -> DataComparison {
    let here: std::collections::BTreeMap<&str, &FolderCount> = found.folders.iter().map(|f| (f.name.as_str(), f)).collect();
    let mut c = DataComparison {
        present: true,
        marker: found.marker,
        folders_expected: expected.folders.len() as u64,
        files_expected: expected.folders.iter().map(|f| f.files).sum(),
        files_found: found.folders.iter().map(|f| f.files).sum(),
        bytes_expected: expected.folders.iter().map(|f| f.bytes).sum(),
        bytes_found: found.folders.iter().map(|f| f.bytes).sum(),
        samples: expected.samples.len() as u64,
        ..Default::default()
    };
    for f in &expected.folders {
        match here.get(f.name.as_str()) {
            None => c.folders_missing += 1,
            Some(h) if h.files != f.files || h.bytes != f.bytes => c.folders_differ += 1,
            Some(_) => {}
        }
    }
    c.samples_differ = expected.samples.iter().filter(|s| hash(&s.path).as_deref() != Some(s.sha256.as_str())).count() as u64;
    c.matches = c.marker && c.folders_missing == 0 && c.folders_differ == 0 && c.samples_differ == 0;
    c
}

/// Name of a new package folder.
pub fn dir_name(now: u64) -> String {
    format!("{DIR_PREFIX}{now}")
}

/// A package folder's name as [`dir_name`] makes it.
pub fn valid_dir_name(name: &str) -> bool {
    name.strip_prefix(DIR_PREFIX).is_some_and(|n| !n.is_empty() && n.len() <= 20 && n.chars().all(|c| c.is_ascii_digit()))
}

/// A package folder: a volume path whose last part is a package name.
pub fn valid_package_dir(path: &str) -> bool {
    crate::validate::valid_managed_path(path) && path.rsplit('/').next().is_some_and(valid_dir_name)
}

/// A passphrase the helper accepts: long enough, printable, no line breaks.
pub fn valid_passphrase(p: &str) -> bool {
    let n = p.chars().count();
    (MIN_PASSPHRASE..=MAX_PASSPHRASE).contains(&n) && !p.chars().any(char::is_control) && p.trim() == p
}

/// Start of a secret age key. Only hybrid post-quantum keys are used
/// (ML-KEM-768 with X25519): backups may lie around for years.
pub const SECRET_KEY_PREFIX: &str = "AGE-SECRET-KEY-PQ-1";

/// Length of a public key: prefix, 1216 bytes in base32, checksum.
const RECIPIENT_LEN: usize = 1959;

/// Whether a text has the form of a public age key; the agent and the
/// helper also check its checksum.
pub fn recipient_form(r: &str) -> bool {
    r.len() == RECIPIENT_LEN
        && r.strip_prefix("age1pq1").is_some_and(|k| k.bytes().all(|b| b"023456789acdefghjklmnpqrstuvwxyz".contains(&b)))
}

/// Why a backup plan cannot be used; its target folder is checked against
/// the installation by the agent.
pub fn backup_plan_problem(p: &ncm_api::BackupPlan) -> Option<&'static str> {
    if !crate::validate::valid_managed_path(&p.target_dir) || p.target_dir.split('/').count() < 3 {
        return Some("move-target-invalid");
    }
    if !recipient_form(&p.recipient) {
        return Some("backup-key-invalid");
    }
    if !(1..=30).contains(&p.every_days) || p.hour > 23 || !(1..=50).contains(&p.keep) {
        return Some("invalid");
    }
    None
}

/// Seconds before a failed backup is tried again.
const BACKUP_RETRY: u64 = 6 * 3600;

/// Whether a backup is due. `hour` is the NAS's hour now. The plan's hour
/// counts, with room for summer time; a NAS that was off then catches up
/// once a day has passed.
pub fn backup_due(p: &ncm_api::BackupPlan, last_at: Option<u64>, last_try: Option<u64>, now: u64, hour: u32) -> bool {
    const DAY: u64 = 24 * 3600;
    if !p.enabled || last_try.is_some_and(|t| now < t.saturating_add(BACKUP_RETRY)) {
        return false;
    }
    let period = u64::from(p.every_days) * DAY;
    match last_at {
        None => hour == p.hour || last_try.is_some(),
        Some(last) => {
            let age = now.saturating_sub(last);
            (hour == p.hour && age + 3 * 3600 >= period) || age >= period + DAY
        }
    }
}

/// Backups beyond the `keep` newest, oldest first; `made` holds name and time.
pub fn backups_to_remove(mut made: Vec<(String, u64)>, keep: u32) -> Vec<String> {
    made.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
    let surplus = made.len().saturating_sub(usize::try_from(keep).unwrap_or(usize::MAX).max(1));
    made.into_iter().take(surplus).map(|(name, _)| name).collect()
}

/// Crockford's base32 letters: no I, L, O, U, so nothing is misread.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A passphrase from random bytes: groups of five letters, 5 bits each
/// (30 bytes give 48 letters, 240 bits).
pub fn passphrase_from(random: &[u8]) -> String {
    let mut letters = String::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in random {
        acc = (acc << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            letters.push(char::from(LETTERS[((acc >> bits) & 31) as usize]));
        }
        acc &= (1 << bits) - 1;
    }
    let chars: Vec<char> = letters.chars().collect();
    chars.chunks(6).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// Whether a file of the program folder goes into the package. `rel` is
/// relative to the webroot; data and the main `config.php` stay out (the
/// latter travels encrypted in [`CONFIG`]), and so do DSM's index folders.
pub fn program_entry(rel: &str, is_dir: bool) -> bool {
    if rel.is_empty() || rel.starts_with('/') || rel.split('/').any(|p| p.is_empty() || p == ".." || p == ".") {
        return false;
    }
    if rel.split('/').any(|p| p == "@eaDir" || p == "#recycle" || p == "#snapshot") {
        return false;
    }
    if !is_dir && rel.starts_with("config/") && rel.ends_with(".php") && rel.matches('/').count() == 1 {
        // config.php and *.config.php are in CONFIG.
        return false;
    }
    true
}

/// A symbolic link of the program folder that goes into the package:
/// relative, and its target stays inside the folder (Nextcloud ships such
/// links, e.g. `*.js.map.license`, and its integrity check expects them).
pub fn link_inside(rel: &str, target: &str) -> bool {
    if target.is_empty() || target.len() > 1024 || target.starts_with('/') || target.contains('\0') {
        return false;
    }
    let mut parts: Vec<&str> = rel.split('/').collect();
    parts.pop();
    for p in target.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return false;
                }
            }
            p => parts.push(p),
        }
    }
    !parts.is_empty()
}

/// A file in `config/` that Nextcloud reads as configuration.
pub fn config_file_name(name: &str) -> bool {
    !name.contains('/')
        && (name == "config.php" || name.ends_with(".config.php"))
        && name.len() <= 128
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// The server version in the header of a MariaDB or PostgreSQL dump.
pub fn dump_server_version(head: &str) -> String {
    for line in head.lines().take(20) {
        let rest = line
            .strip_prefix("-- Server version")
            .or_else(|| line.strip_prefix("-- Dumped from database version"))
            .map(|r| r.trim_start_matches([':', ' ', '\t']).trim());
        if let Some(v) = rest
            && !v.is_empty()
            && v.len() <= 64
            && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-_+ ".contains(c))
        {
            return v.to_string();
        }
    }
    String::new()
}

/// Largest piece of a package file read at once.
pub const MAX_CHUNK: u64 = 4 << 20;

/// Largest piece written at once (its base64 fits a helper request).
pub const MAX_WRITE: u64 = 2 << 20;

/// A file of a package folder that may be read.
pub fn package_file(name: &str) -> bool {
    name == MANIFEST || PARTS.contains(&name)
}

fn php_string_pattern(key: &str) -> regex::Regex {
    regex::Regex::new(&format!(r#"['"]{}['"]\s*=>\s*'((?:[^'\\]|\\.)*)'"#, regex::escape(key))).expect("regex")
}

fn php_unescape(v: &str) -> String {
    v.replace("\\'", "'").replace("\\\\", "\\")
}

/// Whether `config.php` sets a key to `true` (`'key' => true`), read
/// without running PHP.
pub fn php_config_true(text: &str, key: &str) -> bool {
    regex::Regex::new(&format!(r#"['"]{}['"]\s*=>\s*(?i:true)\b"#, regex::escape(key))).expect("regex").is_match(text)
}

/// `config.php` with maintenance mode on. A text in another form than
/// Nextcloud writes comes back as it is; `occ` switches it on later.
pub fn with_maintenance(text: &str) -> String {
    let set = regex::Regex::new(r#"(['"]maintenance['"]\s*=>\s*)(?i:true|false)\b"#).expect("regex");
    if set.is_match(text) {
        return set.replace_all(text, "${1}true").into_owned();
    }
    let start = regex::Regex::new(r"(\$CONFIG\s*=\s*(?:array\s*\(|\[))").expect("regex");
    start.replace(text, "${1}\n  'maintenance' => true,").into_owned()
}

/// SQL that lists what still names folders of the old NAS: external
/// storages of the type "Local" and settings with one of the folders
/// `from`. Rows: `E`, mount point, folder; `A` or `P` (settings of apps or
/// of accounts), app, key, count. Values are never read out, they may be
/// private. The table prefix must be plain letters, digits and `_`.
pub fn leftovers_sql(prefix: &str, from: &[&str], external: bool) -> String {
    let like = |f: &str| f.replace('\\', "\\\\\\\\").replace('%', "\\\\%").replace('_', "\\\\_").replace('\'', "\\'");
    let mut sql = String::new();
    if external {
        sql.push_str(&format!(
            "SELECT 'E', m.mount_point, c.value FROM `{prefix}external_mounts` m JOIN `{prefix}external_config` c ON c.mount_id = m.mount_id \
             WHERE c.`key` = 'datadir' AND m.storage_backend IN ('local', '\\\\OC\\\\Files\\\\Storage\\\\Local') ORDER BY 2 LIMIT 200;\n"
        ));
    }
    let hits: Vec<String> = from
        .iter()
        .map(|f| f.trim_end_matches('/'))
        .filter(|f| !f.is_empty())
        .map(|f| format!("configvalue LIKE '%{0}/%' OR configvalue LIKE '%{0}'", like(f)))
        .collect();
    if !hits.is_empty() {
        for (mark, table) in [("A", "appconfig"), ("P", "preferences")] {
            sql.push_str(&format!(
                "SELECT '{mark}', appid, configkey, COUNT(*) FROM `{prefix}{table}` WHERE {} GROUP BY appid, configkey ORDER BY 2, 3 LIMIT 200;\n",
                hits.join(" OR ")
            ));
        }
    }
    sql
}

/// Whether removing the folders `trees` leaves the data folder alone:
/// neither may lie in the other.
pub fn data_is_apart(data: &str, trees: &[&str]) -> bool {
    use crate::validate::is_inside;
    !data.is_empty() && trees.iter().filter(|t| !t.is_empty()).all(|t| !is_inside(data, t) && !is_inside(t, data))
}

/// A plain string value of `config.php` (`'key' => 'value'`), read without
/// running PHP. Values written as expressions are not found.
pub fn php_config_string(text: &str, key: &str) -> Option<String> {
    php_string_pattern(key).captures(text).map(|c| php_unescape(&c[1]))
}

/// A list of plain strings of `config.php` (`'key' => ['a', 'b']` or
/// `array(0 => 'a', …)`).
pub fn php_config_list(text: &str, key: &str) -> Vec<String> {
    let start = regex::Regex::new(&format!(r#"['"]{}['"]\s*=>\s*(?:array\s*\(|\[)"#, regex::escape(key))).expect("regex");
    let Some(m) = start.find(text) else { return Vec::new() };
    let rest = &text[m.end()..];
    let end = rest.find([')', ']']).unwrap_or(rest.len());
    let item = regex::Regex::new(r"(?:\d+\s*=>\s*)?'((?:[^'\\]|\\.)*)'").expect("regex");
    item.captures_iter(&rest[..end]).map(|c| php_unescape(&c[1])).collect()
}

/// The host of a URL such as `overwrite.cli.url`.
pub fn url_host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    if host.starts_with('[') {
        host.split(']').next().unwrap_or_default().trim_start_matches('[').to_string()
    } else {
        host.split(':').next().unwrap_or_default().to_string()
    }
}

/// The volume of a path, e.g. `/volume1` for `/volume1/web/nextcloud`.
pub fn volume_of(path: &str) -> Option<&str> {
    let rest = path.strip_prefix('/')?;
    let first = rest.split('/').next()?;
    (first.starts_with("volume") && first.len() > 6 && first[6..].chars().all(|c| c.is_ascii_digit())).then(|| &path[..=first.len()])
}

/// An installation the manager already knows on this NAS.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    pub webroot: String,
    pub hostname: String,
}

fn check(key: &str, state: ncm_api::Severity, args: &[(&str, String)]) -> ncm_api::MoveCheck {
    ncm_api::MoveCheck { key: key.into(), state, args: args.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect() }
}

/// Whether this NAS can take a package: what the import needs, and what the
/// user has to know before. Paths stay as they are until other volumes are
/// supported.
pub fn target_checks(i: &ncm_api::MoveInspection, facts: &ncm_api::SystemFacts, known: &[Known]) -> Vec<ncm_api::MoveCheck> {
    use ncm_api::Severity::{Critical, Info, Ok, Warning};
    let mut out = Vec::new();
    let bytes = |n: u64| n.to_string();
    if i.program_refused > 0 {
        out.push(check("move-check-program-refused", Critical, &[("count", bytes(i.program_refused))]));
    }
    // A container installation brings PHP and its web server in the image.
    let docker = i.profile.as_ref().is_some_and(|p| p.runtime.kind == ncm_api::RuntimeKind::Docker);
    if docker {
        let image = i.profile.as_ref().map(|p| p.runtime.image.clone()).unwrap_or_default();
        out.push(check("move-check-image", Info, &[("image", image)]));
    } else {
        let php_ok = facts.php_versions.contains(&i.php_version) && facts.php_backends.contains_key(&i.php_version);
        out.push(check("move-check-php", if php_ok { Ok } else { Critical }, &[("version", i.php_version.clone())]));
        out.push(check("move-check-web-station", if facts.web_station { Ok } else { Critical }, &[]));
    }
    if i.backend == "apache" {
        out.push(check("move-check-apache", if facts.apache24 { Ok } else { Critical }, &[]));
    }
    if let Some(p) = i.profile.as_ref().filter(|_| !docker) {
        // The user's own nginx rules are not in the package: the import
        // writes the manager's.
        if p.runtime.web_server == ncm_api::WebServer::Nginx && p.kept.leave_web_conf {
            out.push(check("move-check-nginx-rules", Warning, &[]));
        }
        if p.database.kind == ncm_api::DatabaseKind::Mariadb10Package {
            out.push(check("move-check-mariadb10-package", if facts.mariadb10_package { Ok } else { Critical }, &[]));
            out.push(check("move-check-mariadb10-login", Info, &[("name", p.database.name.clone()), ("user", p.database.user.clone())]));
            if i.blocks.iter().any(|b| b == "mariadb10_cnf") {
                out.push(check("move-check-mariadb10-restart", Info, &[]));
            }
        }
        if p.cache.kind == ncm_api::CacheKind::RedisPackage {
            out.push(check("move-check-redis-package", if facts.redis_package { Ok } else { Critical }, &[]));
            // Set up by hand on the old NAS: so it has to be here.
            if !i.blocks.iter().any(|b| b == "redis_package_conf") {
                out.push(check("move-check-redis-package-own", Warning, &[]));
            }
        }
    }
    // Database and Redis in a Compose project of the user's own: the
    // manager does not start foreign compose files as root; the user brings
    // the project (without its database folder) and starts it first.
    let own_containers = i.project_files.is_empty()
        && i.profile.as_ref().is_some_and(|p| {
            p.database.kind == ncm_api::DatabaseKind::MariadbContainer || p.cache.kind == ncm_api::CacheKind::RedisContainer
        });
    if !i.project_files.is_empty() || own_containers {
        out.push(check("move-check-container-manager", if facts.container_manager { Ok } else { Critical }, &[]));
    }
    if own_containers {
        let project = i.profile.as_ref().map(|p| p.paths.project.clone()).unwrap_or_default();
        out.push(check("move-check-own-containers", Warning, &[("path", project)]));
    }
    let mut paths: Vec<&str> = vec![i.webroot.as_str(), i.data.as_str()];
    if !i.project.is_empty() {
        paths.push(&i.project);
    }
    for path in paths.into_iter().filter(|p| !p.is_empty()) {
        let volume = volume_of(path).unwrap_or_default();
        let found = facts.volumes.iter().find(|v| v.path == volume);
        out.push(check(
            "move-check-volume",
            if found.is_some() { Ok } else { Critical },
            &[("path", path.to_string()), ("volume", volume.to_string())],
        ));
    }
    // Program and database come out of the package; the data folder is moved by the user.
    let need = i.program_bytes + i.database_bytes.saturating_mul(3);
    if let Some(v) = volume_of(&i.webroot).and_then(|vol| facts.volumes.iter().find(|v| v.path == vol)) {
        let enough = v.free_bytes == 0 || v.free_bytes > need;
        out.push(check(
            "move-check-space",
            if enough { Ok } else { Critical },
            &[("need", bytes(need)), ("free", bytes(v.free_bytes)), ("volume", v.path.clone())],
        ));
    }
    if let Some(v) = volume_of(&i.data).and_then(|vol| facts.volumes.iter().find(|v| v.path == vol))
        && v.free_bytes > 0
        && v.free_bytes < i.data_bytes
    {
        out.push(check(
            "move-check-data-space",
            Critical,
            &[("need", bytes(i.data_bytes)), ("free", bytes(v.free_bytes)), ("volume", v.path.clone())],
        ));
    }
    // Container installations are known by their project folder.
    if known.iter().any(|k| k.webroot == i.webroot || docker && k.webroot == i.project) {
        out.push(check("move-check-webroot-taken", Critical, &[("path", i.webroot.clone())]));
    }
    if !i.hostname.is_empty() && known.iter().any(|k| k.hostname.eq_ignore_ascii_case(&i.hostname)) {
        out.push(check("move-check-hostname-taken", Warning, &[("hostname", i.hostname.clone())]));
    }
    if !facts.arch.is_empty() && !i.architecture.is_empty() && facts.arch != i.architecture {
        out.push(check("move-check-architecture", Info, &[("from", i.architecture.clone()), ("to", facts.arch.clone())]));
    }
    if !i.data_marker {
        out.push(check("move-check-data-marker", Critical, &[]));
    }
    out.push(check(
        "move-check-data-folder",
        Info,
        &[("path", i.data.clone()), ("files", bytes(i.data_files)), ("bytes", bytes(i.data_bytes))],
    ));
    out.push(check("move-check-certificate", Info, &[("hostname", i.hostname.clone())]));
    out
}

/// Folders of the old NAS and where they are on the new one, e.g.
/// `/volume1` → `/volume2` or `/volume1/web/nc` → `/volume1/web/cloud`.
pub type PathMap = std::collections::BTreeMap<String, String>;

/// A map the import accepts: folders on volumes (no `@`/`#` folders), at
/// most 16, none mapped onto itself.
pub fn valid_path_map(map: &PathMap) -> bool {
    map.len() <= 16
        && map.iter().all(|(from, to)| {
            let ok = |p: &str| {
                p.starts_with("/volume") && !p.ends_with('/') && (crate::validate::valid_managed_path(p) || volume_of(p) == Some(p))
            };
            ok(from) && ok(to) && from != to
        })
}

fn path_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "._-@+ ".contains(c)
}

/// Moves every folder of `map` in a text: a folder counts where it is not
/// followed by more of a name (`/volume1` is not `/volume10`). The longest
/// folder wins, and nothing is moved twice.
pub fn map_paths(text: &str, map: &PathMap) -> String {
    if map.is_empty() {
        return text.to_string();
    }
    let mut froms: Vec<&String> = map.keys().collect();
    froms.sort_by_key(|f| std::cmp::Reverse(f.len()));
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let bytes = text.as_bytes();
    'outer: while i < text.len() {
        if bytes[i] == b'/' {
            for from in &froms {
                if text[i..].starts_with(from.as_str()) {
                    let next = text[i + from.len()..].chars().next();
                    if !next.is_some_and(path_char) {
                        out.push_str(&map[*from]);
                        i += from.len();
                        continue 'outer;
                    }
                }
            }
        }
        let c = text[i..].chars().next().unwrap_or_default();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// SQL that renames the storage of the data folder after a move to another
/// folder (`local::<folder>/`, as Nextcloud names it). Folders are quoted
/// for SQL; the table prefix must be plain letters, digits and `_`.
pub fn storage_rename_sql(prefix: &str, old: &str, new: &str) -> String {
    let q = |s: &str| s.replace('\\', "\\\\").replace('\'', "\\'");
    let id = |d: &str| format!("local::{}/", d.trim_end_matches('/'));
    format!("UPDATE `{prefix}storages` SET id = '{}' WHERE id = '{}';\n", q(&id(new)), q(&id(old)))
}

/// Folders on the NAS that a compose file of the manager mounts for a
/// container installation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DockerPaths {
    pub webroot: String,
    pub data: String,
    pub database: String,
    pub backups: String,
}

/// Reads the folders from the manager's own compose file; `None` if program,
/// data or database folder is missing.
pub fn docker_paths(compose: &str) -> Option<DockerPaths> {
    let source = |dest: &str| {
        compose.lines().find_map(|l| {
            let v = l.trim().strip_prefix("- ")?.trim().trim_matches('"');
            v.strip_suffix(dest)?.strip_suffix(':').filter(|s| s.starts_with('/')).map(str::to_string)
        })
    };
    Some(DockerPaths {
        webroot: source("/var/www/html")?,
        data: source("/var/www/html/data")?,
        database: source("/var/lib/mysql")?,
        backups: source("/backups").unwrap_or_default(),
    })
}

/// Lines of one service in a compose file of the manager.
fn service_lines<'a>(compose: &'a str, service: &str) -> Vec<&'a str> {
    let head = format!("  {service}:");
    compose.lines().skip_while(|l| *l != head).skip(1).take_while(|l| l.starts_with("   ") || l.trim().is_empty()).collect()
}

/// Services of `wanted` that the compose file has, in that order.
pub fn compose_services<'a>(compose: &str, wanted: &[&'a str]) -> Vec<&'a str> {
    wanted.iter().copied().filter(|s| compose.lines().any(|l| l == format!("  {s}:"))).collect()
}

/// Image of the app container.
pub fn compose_app_image(compose: &str) -> Option<String> {
    service_lines(compose, "app").iter().find_map(|l| l.trim().strip_prefix("image: ")).map(|v| v.trim_matches('"').to_string())
}

/// Port on this NAS's loopback address behind which the app answers.
pub fn compose_app_port(compose: &str) -> Option<u16> {
    service_lines(compose, "app").iter().find_map(|l| {
        let v = l.trim().strip_prefix("- ")?.trim_matches('"');
        v.strip_prefix("127.0.0.1:")?.strip_suffix(":80")?.parse().ok()
    })
}

/// The manager's compose file under another project name. Project and
/// containers are named after the folder: with the old names, the manager's
/// next change would start a second project on the same database folder.
pub fn rename_project(compose: &str, old: &str, new: &str) -> String {
    if old == new {
        return compose.to_string();
    }
    let (name, container) = (format!("name: {old}"), format!("    container_name: {old}-"));
    let mut text: String = compose
        .lines()
        .map(|l| {
            let l = if l == name {
                format!("name: {new}")
            } else if let Some(rest) = l.strip_prefix(&container) {
                format!("    container_name: {new}-{rest}")
            } else {
                l.to_string()
            };
            l + "\n"
        })
        .collect();
    if !compose.ends_with('\n') {
        text.pop();
    }
    text
}

/// How the Nextcloud in the image relates to the one in the package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageVersion {
    Same,
    /// The image brings the newer version itself when it starts.
    Newer,
    /// The image refuses to start: going back is not supported.
    Older,
    /// More than one major version ahead: the image refuses to start.
    TooNew,
}

pub fn image_version(image: &str, package: &str) -> Option<ImageVersion> {
    let parse = |v: &str| -> Option<Vec<u32>> { v.trim().split('.').take(3).map(|p| p.parse().ok()).collect() };
    let (i, p) = (parse(image)?, parse(package)?);
    if i.len() < 3 || p.len() < 3 {
        return None;
    }
    Some(match i.cmp(&p) {
        std::cmp::Ordering::Equal => ImageVersion::Same,
        std::cmp::Ordering::Less => ImageVersion::Older,
        std::cmp::Ordering::Greater if i[0] > p[0] + 1 => ImageVersion::TooNew,
        std::cmp::Ordering::Greater => ImageVersion::Newer,
    })
}

/// Socket files of Synology's MariaDB 10 package (the second is a link).
pub const MARIADB10_SOCKETS: &[&str] = &["/run/mysqld/mysqld10.sock", "/run/mysqld/mysqld.sock"];

/// A password of the database's `root` the helper passes on (may be empty).
pub fn valid_database_password(p: &str) -> bool {
    p.chars().count() <= MAX_PASSPHRASE && !p.chars().any(char::is_control)
}

fn sql_text(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// Whether names from `config.php` can go into [`create_database_sql`].
pub fn plain_database_names(name: &str, user: &str) -> bool {
    let plain = |s: &str, more: &str| !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c));
    plain(name, "_") && plain(user, "_.-") && !user.eq_ignore_ascii_case("root")
}

/// SQL that tells how many accounts are called `user` and how many tables
/// `name` holds, as two lines.
pub fn database_taken_sql(name: &str, user: &str) -> String {
    format!(
        "SELECT COUNT(*) FROM mysql.user WHERE User = {};\nSELECT COUNT(*) FROM information_schema.tables WHERE table_schema = {};\n",
        sql_text(user),
        sql_text(name)
    )
}

/// SQL that makes one empty database and one local account that may use
/// only this database; the account first, so a password MariaDB refuses
/// leaves nothing behind. Names must pass [`plain_database_names`].
pub fn create_database_sql(name: &str, user: &str, password: &str) -> String {
    // `_` is a wildcard in GRANT: escaped, or `nc_1` would open `ncx1` too.
    let pattern = name.replace('_', "\\_");
    format!(
        "SET SESSION sql_mode = '';\n\
         CREATE USER {user}@'localhost' IDENTIFIED BY {password};\n\
         CREATE DATABASE IF NOT EXISTS `{name}` CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci;\n\
         GRANT ALL PRIVILEGES ON `{pattern}`.* TO {user}@'localhost';\n",
        user = sql_text(user),
        password = sql_text(password),
    )
}

/// SQL that empties a database.
pub fn empty_database_sql(name: &str) -> String {
    format!("DROP DATABASE `{name}`; CREATE DATABASE `{name}` CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci;\n")
}

/// Why a manifest cannot be used here.
pub fn manifest_problem(m: &Manifest) -> Option<&'static str> {
    if m.format > FORMAT {
        return Some("move-format-newer");
    }
    if m.files.len() != PARTS.len() || PARTS.iter().zip(&m.files).any(|(p, f)| *p != f.name) {
        return Some("move-parts");
    }
    if m.files.iter().any(|f| f.sha256.len() != 64 || !f.sha256.chars().all(|c| c.is_ascii_hexdigit())) {
        return Some("move-parts");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> Manifest {
        Manifest {
            format: FORMAT,
            id: "abc".into(),
            kind: PackageKind::Trial,
            created_at: 1,
            manager_version: "0.5.0".into(),
            runtime: ncm_api::InstanceKind::Native,
            nextcloud_version: "35.0.3".into(),
            php_version: "8.4".into(),
            database: "mysql".into(),
            database_version: "11.8.9-MariaDB".into(),
            dsm_version: "7.3.1".into(),
            architecture: "x86_64".into(),
            public_key: false,
            files: PARTS.iter().map(|p| PartFile { name: (*p).into(), size: 10, sha256: "a".repeat(64) }).collect(),
        }
    }

    #[test]
    fn package_names() {
        assert!(valid_dir_name(&dir_name(1_766_000_000)));
        for bad in ["ncm-move-", "ncm-move-12a", "ncm-move-1/2", "other-1", "ncm-move-123456789012345678901"] {
            assert!(!valid_dir_name(bad), "{bad}");
        }
        assert!(valid_package_dir("/volume1/backup/ncm-move-17"));
        assert!(!valid_package_dir("/volume1/backup/other"));
        assert!(!valid_package_dir("/volume1/@appstore/ncm-move-17"));
        assert!(!valid_package_dir("/volume1/backup/../ncm-move-17"));
    }

    #[test]
    fn passphrases() {
        let p = passphrase_from(&[0xA5; 30]);
        assert_eq!(p.len(), 48 + 7, "{p}");
        assert!(valid_passphrase(&p));
        assert!(p.chars().all(|c| c == '-' || LETTERS.contains(&(c as u8))));
        assert_ne!(passphrase_from(&[1; 30]), passphrase_from(&[2; 30]));
        assert!(!valid_passphrase("short"));
        assert!(!valid_passphrase(" leading space is refused here"));
        assert!(!valid_passphrase("line\nbreak in a long passphrase"));
        assert!(valid_passphrase("a long passphrase of my own"));
        assert!(!valid_passphrase(&"x".repeat(MAX_PASSPHRASE + 1)));
    }

    #[test]
    fn maintenance_is_read_from_config() {
        assert!(php_config_true("  'maintenance' => true,", "maintenance"));
        assert!(php_config_true("\"maintenance\"=>TRUE", "maintenance"));
        assert!(!php_config_true("  'maintenance' => false,", "maintenance"));
        assert!(!php_config_true("  'maintenance_window_start' => true,", "maintenance"));
        assert!(!php_config_true("", "maintenance"));
    }

    #[test]
    fn maintenance_is_switched_on_in_the_text() {
        let on = |t: &str| {
            let n = with_maintenance(t);
            assert!(php_config_true(&n, "maintenance"), "{n}");
            n
        };
        assert_eq!(
            on("  'maintenance' => false,\n  'maintenance_window_start' => 1,"),
            "  'maintenance' => true,\n  'maintenance_window_start' => 1,"
        );
        assert_eq!(on("'maintenance' => true,"), "'maintenance' => true,");
        assert!(on("<?php\n$CONFIG = array (\n  'a' => 'b',\n);\n").contains("'a' => 'b'"));
        assert!(on("<?php\n$CONFIG = [\n  'a' => 'b',\n];\n").contains("'a' => 'b'"));
        assert_eq!(with_maintenance("<?php return 1;"), "<?php return 1;");
    }

    #[test]
    fn leftovers_are_searched_by_whole_folders() {
        let sql = leftovers_sql("oc_", &["/volume1/my_data", "/volume1/a%b'c/"], true);
        assert_eq!(sql.lines().count(), 3);
        assert!(sql.contains(r"LIKE '%/volume1/my\\_data/%' OR configvalue LIKE '%/volume1/my\\_data'"), "{sql}");
        assert!(sql.contains(r"a\\%b\'c/%'"), "{sql}");
        assert!(sql.contains("`oc_external_mounts`") && sql.contains("`oc_appconfig`") && sql.contains("`oc_preferences`"));
        // Values themselves are not asked for.
        assert!(!sql.contains("SELECT 'A', appid, configkey, configvalue"));
        assert_eq!(leftovers_sql("oc_", &[], false), "");
    }

    #[test]
    fn data_folders_are_never_in_the_way() {
        let trees = ["/volume1/web/nc", "/volume1/docker/nc/mariadb", ""];
        assert!(data_is_apart("/volume1/nc-data", &trees));
        assert!(data_is_apart("/volume1/web/nc-data", &trees));
        assert!(!data_is_apart("/volume1/web/nc/data", &trees));
        assert!(!data_is_apart("/volume1/web/nc", &trees));
        // A program folder inside the data folder: the data stays whole.
        assert!(!data_is_apart("/volume1/web", &trees));
        // Not knowing where the data is means removing nothing.
        assert!(!data_is_apart("", &trees));
    }

    fn plan() -> ncm_api::BackupPlan {
        ncm_api::BackupPlan {
            enabled: true,
            target_dir: "/volume1/backup".into(),
            recipient: format!("age1pq1{}", "q".repeat(RECIPIENT_LEN - 7)),
            every_days: 7,
            hour: 3,
            keep: 2,
        }
    }

    #[test]
    fn backup_plans_are_checked() {
        assert_eq!(backup_plan_problem(&plan()), None);
        for (bad, why) in [
            (ncm_api::BackupPlan { target_dir: "/etc".into(), ..plan() }, "move-target-invalid"),
            (ncm_api::BackupPlan { target_dir: "/volume1/@appdata/x".into(), ..plan() }, "move-target-invalid"),
            (ncm_api::BackupPlan { recipient: "a passphrase is no key".into(), ..plan() }, "backup-key-invalid"),
            (ncm_api::BackupPlan { recipient: plan().recipient.to_uppercase(), ..plan() }, "backup-key-invalid"),
            (ncm_api::BackupPlan { every_days: 0, ..plan() }, "invalid"),
            (ncm_api::BackupPlan { hour: 24, ..plan() }, "invalid"),
            (ncm_api::BackupPlan { keep: 0, ..plan() }, "invalid"),
        ] {
            assert_eq!(backup_plan_problem(&bad), Some(why), "{bad:?}");
        }
    }

    #[test]
    fn backups_come_due() {
        let (p, day, hour) = (plan(), 24 * 3600, 3600);
        let now = 100 * day;
        // The first one waits for its hour.
        assert!(!backup_due(&p, None, None, now, 2));
        assert!(backup_due(&p, None, None, now, 3));
        // Then every seven days, also when the clock changes.
        assert!(!backup_due(&p, Some(now - 6 * day), Some(now - 6 * day), now, 3));
        assert!(backup_due(&p, Some(now - 7 * day), Some(now - 7 * day), now, 3));
        assert!(backup_due(&p, Some(now - 7 * day + hour), Some(now - 7 * day + hour), now, 3));
        assert!(!backup_due(&p, Some(now - 7 * day), Some(now - 7 * day), now, 12));
        // Switched off at that hour: made up for later.
        assert!(backup_due(&p, Some(now - 8 * day), Some(now - 8 * day), now, 12));
        // A failure is tried again after a while, at any hour.
        assert!(!backup_due(&p, Some(now - 9 * day), Some(now - hour), now, 3));
        assert!(backup_due(&p, None, Some(now - 7 * hour), now, 12));
        assert!(!backup_due(&ncm_api::BackupPlan { enabled: false, ..p }, None, None, now, 3));
    }

    #[test]
    fn only_surplus_backups_go() {
        let made = |n: &[(&str, u64)]| n.iter().map(|(a, b)| ((*a).to_string(), *b)).collect::<Vec<_>>();
        assert_eq!(backups_to_remove(made(&[("c", 3), ("a", 1), ("b", 2)]), 2), ["a"]);
        assert_eq!(backups_to_remove(made(&[("b", 1), ("a", 1), ("c", 1)]), 1), ["a", "b"]);
        assert!(backups_to_remove(made(&[("a", 1)]), 5).is_empty());
        // Never the last one, whatever the plan says.
        assert!(backups_to_remove(made(&[("a", 1)]), 0).is_empty());
    }

    #[test]
    fn program_entries() {
        assert!(program_entry("index.php", false));
        assert!(program_entry("apps/files/appinfo/info.xml", false));
        assert!(program_entry("config", true));
        assert!(program_entry("config/.htaccess", false));
        assert!(program_entry("config/CAN_INSTALL", false));
        assert!(!program_entry("config/config.php", false));
        assert!(!program_entry("config/redis.config.php", false));
        assert!(program_entry("apps/x/config/a.php", false));
        assert!(!program_entry("apps/@eaDir/x", false));
        assert!(!program_entry("../etc/passwd", false));
        assert!(!program_entry("/etc/passwd", false));
        assert!(!program_entry("a//b", false));
        assert!(!program_entry("", true));
    }

    #[test]
    fn links() {
        assert!(link_inside("dist/a.js.map.license", "a.js.license"));
        assert!(link_inside("apps/x/js/a.license", "../../../dist/a.license"));
        assert!(!link_inside("apps/x/js/a.license", "../../../../etc/passwd"));
        assert!(!link_inside("a", "/etc/passwd"));
        assert!(!link_inside("a", ""));
        assert!(!link_inside("a", ".."));
        assert!(!link_inside("a/b", "../.."));
    }

    #[test]
    fn config_php_values() {
        let text = r#"<?php
$CONFIG = array (
  'instanceid' => 'oc1234',
  'trusted_domains' =>
  array (
    0 => 'cloud.example.test',
    1 => '192.0.2.5',
  ),
  'datadirectory' => '/volume1/nextcloud-data',
  'overwrite.cli.url' => 'https://cloud.example.test',
  'dbname' => 'it\'s',
  "dbtype" => 'mysql',
);"#;
        assert_eq!(php_config_string(text, "datadirectory").as_deref(), Some("/volume1/nextcloud-data"));
        assert_eq!(php_config_string(text, "dbtype").as_deref(), Some("mysql"));
        assert_eq!(php_config_string(text, "dbname").as_deref(), Some("it's"));
        assert_eq!(php_config_string(text, "missing"), None);
        assert_eq!(php_config_list(text, "trusted_domains"), ["cloud.example.test", "192.0.2.5"]);
        assert_eq!(php_config_list("'trusted_domains' => ['a', 'b'],", "trusted_domains"), ["a", "b"]);
        assert_eq!(url_host("https://cloud.example.test:8443/nc"), "cloud.example.test");
        assert_eq!(url_host("http://[::1]:80/"), "::1");
        assert_eq!(volume_of("/volume12/web/x"), Some("/volume12"));
        assert_eq!(volume_of("/volumeX/web"), None);
        assert_eq!(volume_of("/etc"), None);
    }

    fn inspection() -> ncm_api::MoveInspection {
        ncm_api::MoveInspection {
            php_version: "8.4".into(),
            architecture: "x86_64".into(),
            hostname: "cloud.example.test".into(),
            webroot: "/volume1/web/nextcloud".into(),
            data: "/volume2/nextcloud-data".into(),
            project: "/volume1/docker/ncstack".into(),
            backend: "apache".into(),
            project_files: vec!["compose.yaml".into()],
            program_bytes: 800,
            database_bytes: 100,
            data_bytes: 5000,
            data_marker: true,
            ..Default::default()
        }
    }

    fn facts() -> ncm_api::SystemFacts {
        ncm_api::SystemFacts {
            arch: "x86_64".into(),
            php_versions: vec!["8.4".into()],
            php_backends: [("8.4".to_string(), 13)].into_iter().collect(),
            web_station: true,
            container_manager: true,
            apache24: true,
            volumes: vec![
                ncm_api::VolumeInfo { path: "/volume1".into(), free_bytes: 10_000, ..Default::default() },
                ncm_api::VolumeInfo { path: "/volume2".into(), free_bytes: 10_000, ..Default::default() },
            ],
            ..Default::default()
        }
    }

    fn states(checks: &[ncm_api::MoveCheck]) -> Vec<(String, ncm_api::Severity)> {
        checks.iter().map(|c| (c.key.clone(), c.state)).collect()
    }

    #[test]
    fn a_fitting_nas_passes() {
        let checks = target_checks(&inspection(), &facts(), &[]);
        assert!(checks.iter().all(|c| c.state <= ncm_api::Severity::Info), "{:?}", states(&checks));
        assert_eq!(checks.iter().filter(|c| c.key == "move-check-volume").count(), 3);
    }

    #[test]
    fn own_containers_are_named() {
        let mut i = inspection();
        i.project_files.clear();
        i.profile = Some(Box::new(ncm_api::Profile::default()));
        let s = states(&target_checks(&i, &facts(), &[]));
        assert!(s.contains(&("move-check-own-containers".to_string(), ncm_api::Severity::Warning)), "{s:?}");
        assert!(s.contains(&("move-check-container-manager".to_string(), ncm_api::Severity::Ok)), "{s:?}");
        i.project_files = vec!["compose.yaml".into()];
        assert!(!states(&target_checks(&i, &facts(), &[])).iter().any(|(k, _)| k == "move-check-own-containers"));
    }

    #[test]
    fn nginx_and_the_redis_package_are_checked() {
        use ncm_api::Severity::{Critical, Ok, Warning};
        let mut i = inspection();
        i.backend = "nginx".into();
        let mut p = ncm_api::Profile::default();
        p.runtime.web_server = ncm_api::WebServer::Nginx;
        p.cache.kind = ncm_api::CacheKind::RedisPackage;
        i.profile = Some(Box::new(p.clone()));
        i.blocks = vec!["redis_package_conf".into()];
        let mut f = facts();
        f.apache24 = false;
        let s = states(&target_checks(&i, &f, &[]));
        assert!(s.contains(&("move-check-redis-package".to_string(), Critical)), "{s:?}");
        assert!(!s.iter().any(|(k, _)| k.starts_with("move-check-apache") || k.starts_with("move-check-nginx")), "{s:?}");
        f.redis_package = true;
        let s = states(&target_checks(&i, &f, &[]));
        assert!(s.contains(&("move-check-redis-package".to_string(), Ok)), "{s:?}");
        assert!(s.iter().all(|(_, state)| *state < Warning), "{s:?}");
        p.kept.leave_web_conf = true;
        i.profile = Some(Box::new(p));
        i.blocks.clear();
        let s = states(&target_checks(&i, &f, &[]));
        assert!(s.contains(&("move-check-nginx-rules".to_string(), Warning)), "{s:?}");
        assert!(s.contains(&("move-check-redis-package-own".to_string(), Warning)), "{s:?}");
    }

    fn docker_profile() -> ncm_api::Profile {
        let mut p = ncm_api::Profile::default();
        p.runtime.kind = ncm_api::RuntimeKind::Docker;
        p.hostname = "cloud.example.test".into();
        p.paths.project = "/volume1/docker/nc".into();
        p.paths.webroot = "/volume1/docker/nc/html".into();
        p.paths.data = "/volume2/nc data".into();
        p.paths.database = "/volume1/docker/nc/mariadb".into();
        p.paths.backups = "/volume1/docker/nc/backups".into();
        p
    }

    #[test]
    fn the_managers_compose_file_is_read() {
        let text = crate::config::compose::docker_services(&docker_profile(), 18080);
        assert_eq!(
            docker_paths(&text),
            Some(DockerPaths {
                webroot: "/volume1/docker/nc/html".into(),
                data: "/volume2/nc data".into(),
                database: "/volume1/docker/nc/mariadb".into(),
                backups: "/volume1/docker/nc/backups".into(),
            })
        );
        assert_eq!(compose_app_image(&text).as_deref(), Some("nextcloud:35-apache"));
        assert_eq!(compose_app_port(&text), Some(18080));
        assert_eq!(compose_services(&text, &["mariadb", "redis", "other"]), ["mariadb", "redis"]);
        let mut p = docker_profile();
        p.cache.kind = ncm_api::CacheKind::ApcuOnly;
        assert_eq!(compose_services(&crate::config::compose::docker_services(&p, 1), &["mariadb", "redis"]), ["mariadb"]);
        let native = crate::config::compose::native_services(&ncm_api::Profile::default());
        assert_eq!((docker_paths(&native), compose_app_image(&native), compose_app_port(&native)), (None, None, None));
    }

    /// The renamed file is the one the manager writes for the new folder.
    #[test]
    fn projects_are_renamed() {
        let mut p = docker_profile();
        let old = crate::config::compose::docker_services(&p, 18080);
        let map: PathMap = [("/volume1/docker/nc".to_string(), "/volume1/docker/cloud".to_string())].into_iter().collect();
        p = serde_json::from_str(&map_paths(&serde_json::to_string(&p).unwrap(), &map)).unwrap();
        let new = crate::config::compose::docker_services(&p, 18080);
        assert_eq!(rename_project(&map_paths(&old, &map), "nc", "cloud"), new);
        assert_eq!(rename_project(&old, "nc", "nc"), old);
        // Only whole names: another project's file stays as it is.
        assert_eq!(rename_project(&old, "n", "x"), old);
        assert_eq!(rename_project("name: a", "a", "b"), "name: b");
    }

    #[test]
    fn image_versions() {
        assert_eq!(image_version("35.0.4.3", "35.0.4"), Some(ImageVersion::Same));
        assert_eq!(image_version("35.0.10.1", "35.0.4"), Some(ImageVersion::Newer));
        assert_eq!(image_version("36.0.0.1", "35.0.4"), Some(ImageVersion::Newer));
        assert_eq!(image_version("37.0.0.1", "35.0.4"), Some(ImageVersion::TooNew));
        assert_eq!(image_version("35.0.3.2", "35.0.4"), Some(ImageVersion::Older));
        assert_eq!(image_version("", "35.0.4"), None);
        assert_eq!(image_version("35", "35.0.4"), None);
    }

    #[test]
    fn container_installations_need_other_things() {
        use ncm_api::Severity::{Critical, Info, Ok};
        let mut i = inspection();
        i.backend = "container".into();
        i.project = "/volume1/docker/nc".into();
        i.webroot = "/volume1/docker/nc/html".into();
        i.profile = Some(Box::new(docker_profile()));
        let mut f = facts();
        f.php_versions.clear();
        f.web_station = false;
        f.apache24 = false;
        let s = states(&target_checks(&i, &f, &[]));
        assert!(s.iter().all(|(_, state)| *state <= Info), "{s:?}");
        assert!(s.contains(&("move-check-container-manager".to_string(), Ok)), "{s:?}");
        assert!(s.contains(&("move-check-image".to_string(), Info)), "{s:?}");
        let known = [Known { webroot: "/volume1/docker/nc".into(), hostname: String::new() }];
        assert!(states(&target_checks(&i, &f, &known)).contains(&("move-check-webroot-taken".to_string(), Critical)));
        f.container_manager = false;
        assert!(states(&target_checks(&i, &f, &[])).contains(&("move-check-container-manager".to_string(), Critical)));
    }

    #[test]
    fn the_mariadb_package_is_checked() {
        use ncm_api::Severity::{Critical, Info, Ok};
        let mut i = inspection();
        let mut p = ncm_api::Profile::default();
        p.database.kind = ncm_api::DatabaseKind::Mariadb10Package;
        i.profile = Some(Box::new(p));
        i.blocks = vec!["mariadb10_cnf".into()];
        let mut f = facts();
        let s = states(&target_checks(&i, &f, &[]));
        assert!(s.contains(&("move-check-mariadb10-package".to_string(), Critical)), "{s:?}");
        f.mariadb10_package = true;
        let s = states(&target_checks(&i, &f, &[]));
        assert!(s.contains(&("move-check-mariadb10-package".to_string(), Ok)), "{s:?}");
        assert!(s.contains(&("move-check-mariadb10-login".to_string(), Info)), "{s:?}");
        assert!(s.contains(&("move-check-mariadb10-restart".to_string(), Info)), "{s:?}");
    }

    #[test]
    fn database_statements_are_quoted() {
        assert!(plain_database_names("nextcloud", "oc_admin"));
        for (n, u) in [("", "nc"), ("nc`; DROP", "nc"), ("nc", "root"), ("nc", "Root"), ("nc", "a'b"), ("nc", ""), ("n-c", "nc")] {
            assert!(!plain_database_names(n, u), "{n} {u}");
        }
        let sql = create_database_sql("nc_1", "nc", r"a'b\c");
        assert!(sql.contains("CREATE DATABASE IF NOT EXISTS `nc_1` "), "{sql}");
        assert!(sql.contains(r"CREATE USER 'nc'@'localhost' IDENTIFIED BY 'a\'b\\c';"), "{sql}");
        assert!(sql.contains(r"ON `nc\_1`.* TO 'nc'@'localhost'"), "{sql}");
        assert_eq!(sql.lines().count(), 4);
        assert!(valid_database_password(""));
        assert!(valid_database_password("a'b\"c"));
        assert!(!valid_database_password("a\nb"));
    }

    #[test]
    fn missing_parts_are_problems() {
        use ncm_api::Severity::{Critical, Info, Warning};
        let mut f = facts();
        f.php_versions = vec!["8.3".into()];
        f.apache24 = false;
        f.container_manager = false;
        f.volumes.truncate(1);
        f.volumes[0].free_bytes = 500;
        f.arch = "aarch64".into();
        let mut i = inspection();
        i.program_refused = 2;
        let known = [Known { webroot: "/volume1/web/nextcloud".into(), hostname: "CLOUD.example.test".into() }];
        let s = states(&target_checks(&i, &f, &known));
        for (key, state) in [
            ("move-check-program-refused", Critical),
            ("move-check-php", Critical),
            ("move-check-apache", Critical),
            ("move-check-container-manager", Critical),
            ("move-check-space", Critical),
            ("move-check-webroot-taken", Critical),
            ("move-check-hostname-taken", Warning),
            ("move-check-architecture", Info),
        ] {
            assert!(s.contains(&(key.to_string(), state)), "{key} {state:?} in {s:?}");
        }
        assert!(s.contains(&("move-check-volume".to_string(), Critical)), "volume2 missing: {s:?}");
    }

    #[test]
    fn storages_are_renamed() {
        assert_eq!(
            storage_rename_sql("oc_", "/volume1/data/", "/volume2/data"),
            "UPDATE `oc_storages` SET id = 'local::/volume2/data/' WHERE id = 'local::/volume1/data/';\n"
        );
        assert!(storage_rename_sql("oc_", "/volume1/it's", "/volume2/x").contains("it\\'s"));
    }

    #[test]
    fn paths_are_moved() {
        let map: PathMap =
            [("/volume1".to_string(), "/volume2".to_string()), ("/volume1/web/nc".to_string(), "/volume3/web/cloud".to_string())]
                .into_iter()
                .collect();
        assert!(valid_path_map(&map));
        let text = "'datadirectory' => '/volume1/data', 'x' => '/volume1/web/nc/apps', '/volume10/y', open_basedir=/volume1/web/nc:/volume1/tmp, /volume1";
        assert_eq!(
            map_paths(text, &map),
            "'datadirectory' => '/volume2/data', 'x' => '/volume3/web/cloud/apps', '/volume10/y', open_basedir=/volume3/web/cloud:/volume2/tmp, /volume2"
        );
        // A swap does not chain.
        let swap: PathMap =
            [("/volume1".to_string(), "/volume2".to_string()), ("/volume2".to_string(), "/volume1".to_string())].into_iter().collect();
        assert_eq!(map_paths("/volume1/a /volume2/b", &swap), "/volume2/a /volume1/b");
        assert_eq!(map_paths("/volume1/web/ncx", &map), "/volume2/web/ncx");
        for bad in [
            [("/etc".to_string(), "/volume2".to_string())],
            [("/volume1/@appstore".to_string(), "/volume2".to_string())],
            [("/volume1".to_string(), "/volume1".to_string())],
            [("/volume1/".to_string(), "/volume2".to_string())],
        ] {
            assert!(!valid_path_map(&bad.into_iter().collect()));
        }
    }

    #[test]
    fn config_files() {
        assert!(config_file_name("config.php"));
        assert!(config_file_name("s3.config.php"));
        assert!(!config_file_name("config.sample.php"));
        assert!(!config_file_name("../config.php"));
        assert!(!config_file_name("a b.config.php"));
    }

    #[test]
    fn dump_versions() {
        let head = "-- MariaDB dump 10.19  Distrib 11.8.9-MariaDB, for debian-linux-gnu (x86_64)\n--\n-- Host: localhost    Database: nextcloud\n-- ------------------------------------------------------\n-- Server version\t11.8.9-MariaDB-ubu2404\n";
        assert_eq!(dump_server_version(head), "11.8.9-MariaDB-ubu2404");
        assert_eq!(dump_server_version("--\n-- Dumped from database version 17.2\n"), "17.2");
        assert_eq!(dump_server_version("-- Server version\t$(rm -rf)\n"), "");
        assert_eq!(dump_server_version("CREATE TABLE x;"), "");
    }

    #[test]
    fn manifests() {
        let m = manifest();
        assert_eq!(manifest_problem(&m), None);
        assert_eq!(m.size(), 40);
        assert!(m.core().files.is_empty());
        let mut newer = m.clone();
        newer.format = FORMAT + 1;
        assert_eq!(manifest_problem(&newer), Some("move-format-newer"));
        let mut missing = m.clone();
        missing.files.pop();
        assert_eq!(manifest_problem(&missing), Some("move-parts"));
        let mut bad = m;
        bad.files[0].sha256 = "zz".into();
        assert_eq!(manifest_problem(&bad), Some("move-parts"));
        let json = serde_json::to_value(manifest()).unwrap();
        assert_eq!(json["kind"], "trial");
        assert_eq!(json["runtime"], "native");
    }

    #[test]
    fn data_folders_are_compared() {
        let folder = |n: &str, files, bytes| FolderCount { name: n.into(), files, bytes, newest: 0 };
        let expected = Inventory {
            folders: vec![folder("alice", 2, 20), folder("bob", 1, 5), folder("", 1, 0)],
            samples: vec![Sample { path: "alice/a".into(), size: 10, sha256: "11".into() }],
            marker: true,
            skipped: 0,
        };
        let same = compare_inventory(&expected, &expected, |_| Some("11".into()));
        assert!(same.matches, "{same:?}");
        let mut found = expected.clone();
        found.folders.remove(1);
        found.folders[0].bytes = 21;
        let c = compare_inventory(&expected, &found, |_| Some("22".into()));
        assert_eq!((c.folders_missing, c.folders_differ, c.samples_differ, c.matches), (1, 1, 1, false));
        found = expected.clone();
        found.marker = false;
        assert!(!compare_inventory(&expected, &found, |_| Some("11".into())).matches);
    }

    #[test]
    fn inventory_summary_has_no_names() {
        let inv = Inventory {
            folders: vec![
                FolderCount { name: "alice".into(), files: 3, bytes: 30, newest: 5 },
                FolderCount { name: String::new(), files: 2, bytes: 1, newest: 1 },
            ],
            samples: vec![Sample { path: "alice/files/a.txt".into(), size: 10, sha256: "b".repeat(64) }],
            marker: true,
            skipped: 0,
        };
        let s = inv.summary();
        assert_eq!((s.folders, s.files, s.bytes, s.samples, s.marker), (2, 5, 31, 1, true));
        assert!(!serde_json::to_string(&s).unwrap().contains("alice"));
    }
}
