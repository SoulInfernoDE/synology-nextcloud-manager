//! Persistent state of the agent in the package's data folder.
//!
//! Files are written to a temporary name and renamed, so a power failure
//! leaves the old or the new version, never half of one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ncm_api::{AuditEntry, Device, DriftReport, Finding, InstanceKind, InstanceSummary, Observed, Profile, Settings};
use ncm_core::plan::Surroundings;
use serde::{Deserialize, Serialize};

/// Name of the package; also the user it runs as.
pub const PACKAGE: &str = match option_env!("NCM_PACKAGE") {
    Some(name) => name,
    None => "NCManager",
};

/// Built for SynoCommunity (`NCM_PACKAGE` set at build time): Package
/// Center's wizard creates the helper's task, and the package's account
/// has the prefix `sc-`.
pub const COMMUNITY: bool = option_env!("NCM_PACKAGE").is_some();

/// The account DSM runs a package as.
pub fn account(package: &str) -> String {
    if COMMUNITY { format!("sc-{package}") } else { package.to_string() }
}

/// Folders of the agent.
#[derive(Debug, Clone)]
pub struct Paths {
    pub var: PathBuf,
}

impl Paths {
    pub fn from_env() -> Self {
        let var = std::env::var_os("NCM_VAR")
            .or_else(|| std::env::var_os("SYNOPKG_PKGVAR"))
            .map_or_else(|| PathBuf::from(format!("/var/packages/{PACKAGE}/var")), PathBuf::from);
        Self { var }
    }

    pub fn socket(&self) -> PathBuf {
        self.var.join("run/agent.sock")
    }
    pub fn state(&self) -> PathBuf {
        self.var.join("state.json")
    }
    pub fn devices(&self) -> PathBuf {
        self.var.join("devices.json")
    }
    pub fn audit(&self) -> PathBuf {
        self.var.join("audit.jsonl")
    }
    pub fn jobs(&self) -> PathBuf {
        self.var.join("jobs")
    }
    pub fn plans(&self) -> PathBuf {
        self.var.join("plans")
    }
    pub fn reports(&self) -> PathBuf {
        self.var.join("reports")
    }
    pub fn log(&self) -> PathBuf {
        self.var.join("agent.log")
    }

    pub fn create(&self) -> std::io::Result<()> {
        for dir in [self.var.clone(), self.var.join("run"), self.jobs(), self.plans(), self.reports()] {
            std::fs::create_dir_all(&dir)?;
        }
        Ok(())
    }
}

/// What the agent remembers about one installation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceRecord {
    pub id: String,
    pub kind: InstanceKind,
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub container: String,
    #[serde(default)]
    pub php: String,
    #[serde(default)]
    pub adopted: bool,
    pub profile: Option<Profile>,
    #[serde(default)]
    pub surroundings: Surroundings,
    pub observed: Option<Observed>,
    #[serde(default)]
    pub findings: Vec<Finding>,
    pub checked_at: Option<u64>,
    /// The profile before a plan changed it, by plan id (for undo).
    #[serde(default)]
    pub profile_history: std::collections::BTreeMap<String, Profile>,
    /// The target before the last save (undo of the plan that applies the
    /// saved target puts this one back).
    #[serde(default)]
    pub target_before_save: Option<Profile>,
    /// The manager's recommendations when the target was last saved.
    #[serde(default)]
    pub recommended_seen: std::collections::BTreeMap<String, String>,
    /// Settings the user decided to keep, with the recommendation at that
    /// time: not offered as an improvement again until it changes.
    #[serde(default)]
    pub kept_choices: std::collections::BTreeMap<String, String>,
    /// The target knows what the installation keeps as found (`Profile::kept`).
    /// Targets saved before 0.4.0 get it once at the next check.
    #[serde(default)]
    pub kept_known: bool,
    /// When the final state of a move was made here.
    #[serde(default)]
    pub moved_at: Option<u64>,
    /// The versions at the last thorough check that worked.
    #[serde(default)]
    pub deep_seen: Option<crate::drift::Versions>,
    /// Problems the administrators know of; `None` until the regular check
    /// of 0.6.9 or later looked once.
    #[serde(default)]
    pub reported: Option<std::collections::BTreeSet<String>>,
    /// Log messages marked as done, by key, and when.
    #[serde(default)]
    pub log_seen: std::collections::BTreeMap<String, u64>,
    /// Version of the manager that made the findings.
    #[serde(default)]
    pub checked_with: String,
}

impl InstanceRecord {
    pub fn summary(&self) -> InstanceSummary {
        let mut counts = ncm_api::FindingCounts::default();
        for f in &self.findings {
            counts.add(f.severity);
        }
        InstanceSummary {
            id: self.id.clone(),
            kind: self.kind,
            name: self.name.clone(),
            path: self.path.clone(),
            version: self.observed.as_ref().and_then(|o| o.nextcloud_version.clone()),
            maintenance: self.observed.as_ref().is_some_and(|o| o.maintenance),
            adopted: self.adopted,
            health: counts.health(),
            counts,
            checked_at: self.checked_at,
            moved_at: self.moved_at,
            trial: false,
        }
    }

    pub fn reference(&self) -> ncm_core::protocol::InstanceRef {
        ncm_core::protocol::InstanceRef {
            kind: self.kind,
            path: self.path.clone(),
            container: self.container.clone(),
            php: self.php.clone(),
        }
    }
}

/// Id of an installation: stable for the same place.
pub fn instance_id(kind: InstanceKind, path: &str) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(format!("{kind:?}:{path}"));
    hex::encode(&digest[..6])
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub settings: Settings,
    /// What Docker Hub said about the official images, by repository.
    #[serde(default)]
    pub image_tags: BTreeMap<String, StoredTags>,
    #[serde(default)]
    pub instances: BTreeMap<String, InstanceRecord>,
    #[serde(default)]
    pub drift: Option<DriftReport>,
    #[serde(default)]
    pub system: ncm_api::SystemFacts,
    /// SHA-256 of the helper the DSM task was created for.
    #[serde(default)]
    pub helper_trusted: Option<String>,
    /// Move packages the manager wrote.
    #[serde(default)]
    pub move_packages: Vec<StoredMovePackage>,
    /// Old NAS this NAS is paired with for a move.
    #[serde(default)]
    pub move_sources: Vec<crate::remote::StoredSource>,
    /// Move packages fetched from another NAS.
    #[serde(default)]
    pub move_received: Vec<StoredMovePackage>,
    /// Webroots set up by a move import (a later import may replace them).
    #[serde(default)]
    pub move_imported: Vec<String>,
    /// Those of them that are still trials (by path).
    #[serde(default)]
    pub move_trials: Vec<String>,
    /// Imported installations that went online as the final state (by path):
    /// no later import replaces them.
    #[serde(default)]
    pub move_finals: Vec<String>,
    /// Regular configuration backups, by installation.
    #[serde(default)]
    pub backup_plans: BTreeMap<String, ncm_api::BackupPlanState>,
    /// The newest messages for paired devices, oldest first.
    #[serde(default)]
    pub messages: Vec<crate::push::Stored>,
    /// Id of the last message ever made.
    #[serde(default)]
    pub message_last: u64,
}

impl State {
    /// The summary of an installation, with what only the whole state knows.
    pub fn summary_of(&self, r: &InstanceRecord) -> InstanceSummary {
        InstanceSummary { trial: self.move_trials.contains(&r.path), ..r.summary() }
    }
}

/// A move package the manager wrote, by installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredMovePackage {
    pub instance: String,
    pub name: String,
    pub dir: String,
    pub created_at: u64,
    /// Made by the regular configuration backup.
    #[serde(default)]
    pub scheduled: bool,
}

/// The state behind a lock, saved after each change.
/// Tags of an official image and when they were asked for.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StoredTags {
    pub fetched_at: u64,
    /// The names asked for besides the newest tags.
    pub names: Vec<String>,
    pub tags: Vec<ncm_core::images::HubTag>,
}

#[derive(Debug)]
pub struct Store {
    path: PathBuf,
    state: Mutex<State>,
}

impl Store {
    pub fn open(path: &Path) -> Self {
        let state = std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { path: path.to_path_buf(), state: Mutex::new(state) }
    }

    pub fn read<T>(&self, f: impl FnOnce(&State) -> T) -> T {
        let guard = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&guard)
    }

    pub fn write<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let mut guard = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let result = f(&mut guard);
        if let Ok(bytes) = serde_json::to_vec_pretty(&*guard) {
            let _ = write_atomic(&self.path, &bytes, 0o600);
        }
        result
    }
}

/// Writes a file through a temporary file and a rename. The temporary file
/// has a random name and is created exclusively, without following links;
/// a link in place of the target is refused (see [`crate::safe_fs`]).
pub fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    crate::safe_fs::write_atomic(path, bytes, mode, None)
}

/// Paired devices.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeviceStore {
    pub devices: Vec<StoredDevice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredDevice {
    pub device: Device,
    /// Public key, SEC1 bytes base64url.
    pub public_key: String,
    /// Latest expiry, whatever the use (another NAS paired for a move).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_latest: Option<u64>,
    /// Where the device is nudged when there is a message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<crate::push::Target>,
}

impl DeviceStore {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self).unwrap_or_default(), 0o600)
    }
}

/// Appends to the audit log and hands the entry to DSM's log.
pub fn audit(paths: &Paths, entry: &AuditEntry) {
    use std::io::Write;
    if let Ok(line) = serde_json::to_string(entry)
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(paths.audit())
    {
        let _ = writeln!(f, "{line}");
    }
    // DSM's Log Center reads the system log.
    let text = format!("{} {} {} via {} from {}: {}", entry.user, entry.action, entry.target, entry.via, entry.from, entry.result);
    let _ = std::process::Command::new("logger")
        .args(["-t", PACKAGE, "-p", "user.notice", "--", &text])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// The last `limit` audit entries, newest first.
pub fn audit_tail(paths: &Paths, limit: usize) -> Vec<AuditEntry> {
    let text = std::fs::read_to_string(paths.audit()).unwrap_or_default();
    let mut entries: Vec<AuditEntry> = text.lines().rev().filter_map(|l| serde_json::from_str(l).ok()).take(limit).collect();
    entries.truncate(limit);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let store = Store::open(&path);
        store.write(|s| s.settings.remote_access = true);
        let again = Store::open(&path);
        assert!(again.read(|s| s.settings.remote_access));
    }

    #[test]
    fn ids_are_stable() {
        assert_eq!(
            instance_id(InstanceKind::Native, "/volume1/web/nextcloud"),
            instance_id(InstanceKind::Native, "/volume1/web/nextcloud")
        );
        assert_ne!(instance_id(InstanceKind::Native, "/a"), instance_id(InstanceKind::Docker, "/a"));
    }
}
