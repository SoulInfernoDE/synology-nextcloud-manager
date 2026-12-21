//! Puts values into the settings of a Redis or database the user runs in a
//! container of their own, when they ask for it (see
//! `ncm_core::own_service` for what is edited and how).
//!
//! Before a Compose file is touched, Compose itself confirms that the file
//! describes exactly the container that runs now (its configuration hash),
//! and that the image is the one in use. So starting the service again
//! changes the values asked for and nothing that waits in the file. If the
//! service does not come back, the file goes back and it is started as before.

use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ncm_api::OwnServiceInfo;
use ncm_core::own_service::{self, OwnKind, Place, Values};
use ncm_core::protocol::{OwnChange, RedisUse};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::exec::Run;
use super::files;
use super::redis::{ContainerInfo, container_of, containers, resolved};

const DOCKER: &str = "/usr/local/bin/docker";
/// Seconds a service may take to write its data before it is stopped hard.
/// Redis has little to write, and started by a shell it never hears that it
/// should stop: the whole time passes.
fn stop_seconds(kind: OwnKind) -> u32 {
    match kind {
        OwnKind::Redis => 30,
        OwnKind::Database => 180,
    }
}

fn longest() -> u32 {
    stop_seconds(OwnKind::Database)
}

/// How the container starts again with its new settings.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "how", rename_all = "snake_case")]
pub enum Start {
    Restart {
        container: String,
        #[serde(default = "longest")]
        stop: u32,
    },
    Recreate {
        container: String,
        project: String,
        folder: String,
        file: String,
        env_file: Option<String>,
        service: String,
        #[serde(default = "longest")]
        stop: u32,
    },
}

impl Start {
    fn container(&self) -> &str {
        match self {
            Self::Restart { container, .. } | Self::Recreate { container, .. } => container,
        }
    }

    fn compose(&self, args: &[&str]) -> Option<Vec<String>> {
        let Self::Recreate { project, folder, file, env_file, .. } = self else { return None };
        let mut out: Vec<String> = ["compose", "-p", project, "--project-directory", folder, "-f", file].map(String::from).to_vec();
        if let Some(e) = env_file {
            out.extend(["--env-file".to_string(), e.clone()]);
        }
        out.extend(args.iter().map(|a| (*a).to_string()));
        Some(out)
    }

    /// Starts the service with what its files say now and waits for it.
    pub fn run(&self) -> Result<(), String> {
        self.run_with(false)
    }

    /// `fresh`: a new container also if only the image's content changed.
    fn run_with(&self, fresh: bool) -> Result<(), String> {
        let args = match self {
            Self::Restart { container, stop } => ["restart", "-t", &stop.to_string(), container].map(String::from).to_vec(),
            Self::Recreate { service, stop, .. } => {
                let stop = stop.to_string();
                let mut args = vec!["up", "-d", "--no-deps", "--no-build", "--pull", "never", "-t", stop.as_str()];
                if fresh {
                    args.push("--force-recreate");
                }
                args.push(service);
                self.compose(&args).ok_or("own-failed")?
            }
        };
        let out = Run::new(DOCKER, args).timeout(600).run();
        if !out.ok() {
            return Err(format!("own-failed: {}", ncm_core::secrets::mask_and_tail(&out.text(), 800)));
        }
        wait_running(self.container())
    }
}

/// Waits until the container runs (and is healthy, if it has a check) and
/// stays so; a service that does not like its settings ends at once.
fn wait_running(container: &str) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(240);
    let mut steady: Option<(String, Instant)> = None;
    // Docker starts a service that ends again and again: that is a no, too.
    let mut restarts: Option<u64> = None;
    while Instant::now() < until {
        let out = Run::new(
            DOCKER,
            [
                "inspect",
                "--type",
                "container",
                "--format",
                "{{.State.Status}} {{if .State.Health}}{{.State.Health.Status}}{{else}}-{{end}} {{.State.StartedAt}} {{.RestartCount}}",
                container,
            ],
        )
        .timeout(30)
        .run();
        let state: Vec<&str> = out.stdout.split_whitespace().collect();
        if let Some(count) = state.get(3).and_then(|c| c.parse::<u64>().ok())
            && count >= *restarts.get_or_insert(count) + 2
        {
            return Err(format!("own-failed: {}", last_words(container)));
        }
        match state.as_slice() {
            ["running", "-" | "healthy", started, ..] => match &steady {
                Some((s, since)) if s == started => {
                    if since.elapsed() > Duration::from_secs(4) {
                        return Ok(());
                    }
                }
                _ => steady = Some(((*started).to_string(), Instant::now())),
            },
            ["exited" | "dead", ..] => return Err(format!("own-failed: {}", last_words(container))),
            _ => steady = None,
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(format!("own-failed: {}", last_words(container)))
}

fn last_words(container: &str) -> String {
    let out = Run::new(DOCKER, ["logs", "--tail", "15", container]).timeout(30).run();
    ncm_core::secrets::mask_and_tail(&out.text(), 600)
}

/// What an undo needs.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Undo {
    pub path: String,
    /// The content before (base64); none if the file is the manager's.
    pub before: Option<String>,
    /// SHA-256 of what the manager wrote.
    pub after: String,
    pub start: Start,
    /// The image the container had, by id, and its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageBack>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ImageBack {
    pub reference: String,
    pub id: String,
}

struct Prepared {
    info: OwnServiceInfo,
    path: PathBuf,
    before: Option<String>,
    after: String,
    start: Start,
}

impl Prepared {
    fn digest(&self) -> String {
        let mut h = Sha256::new();
        for part in [self.path.to_string_lossy().as_bytes(), self.before.as_deref().unwrap_or("\0").as_bytes(), self.after.as_bytes()] {
            h.update((part.len() as u64).to_le_bytes());
            h.update(part);
        }
        hex::encode(h.finalize())
    }
}

/// The container an installation reaches at `used`, whoever runs it.
fn find<'a>(kind: OwnKind, used: &RedisUse, all: &'a [ContainerInfo]) -> Option<&'a ContainerInfo> {
    let list: Vec<&ContainerInfo> = all.iter().filter(|c| if kind == OwnKind::Redis { c.is_redis() } else { c.is_database() }).collect();
    let app = all.iter().find(|c| !used.container.is_empty() && c.name == used.container);
    let port = if kind == OwnKind::Redis { 6379 } else { 3306 };
    container_of(&resolved(used), app, &list, port).map(|i| list[i])
}

fn sha(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

fn find_own<'a>(kind: OwnKind, used: &RedisUse, all: &'a [ContainerInfo]) -> Result<&'a ContainerInfo, String> {
    find(kind, used, all).filter(|c| !c.managed).ok_or_else(|| "own-problem-missing".into())
}

/// Whether a file everyone may write is taken. Not a Compose file, which
/// Compose carries out as root, and not one of MariaDB, which ignores it.
/// What a `redis.conf` says only concerns Redis in its container.
fn shared_is_fine(kind: OwnKind, start: &Start) -> bool {
    kind == OwnKind::Redis && matches!(start, Start::Restart { .. })
}

/// A settings file of the NAS: on a volume, no link, and, unless `shared`,
/// not writable for everyone.
fn read_settings(path: &Path, shared: bool) -> Result<Option<String>, String> {
    let text = path.to_string_lossy();
    if !ncm_core::validate::valid_volume_path(&text) {
        return Err("own-problem-file".into());
    }
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.file_type().is_file() && (shared || m.mode() & 0o002 == 0) && m.len() < 1 << 20 => {
            std::fs::read_to_string(path).map(Some).map_err(|_| "own-problem-file".into())
        }
        _ => Err("own-problem-file".into()),
    }
}

fn prepare(kind: OwnKind, c: &ContainerInfo, values: &Values) -> Result<Prepared, String> {
    if !c.running {
        return Err("own-problem-stopped".into());
    }
    let place = own_service::place(kind, &c.own, values)?;
    // Links are followed once, here; the real path is used from now on.
    let named = Path::new(place.file());
    let path = std::fs::canonicalize(named)
        .or_else(|_| {
            Ok::<_, std::io::Error>(std::fs::canonicalize(named.parent().unwrap_or(named))?.join(named.file_name().unwrap_or_default()))
        })
        .map_err(|_| "own-problem-file")?;
    let start = if matches!(place, Place::Command { .. }) {
        let start = Start::Recreate {
            container: c.name.clone(),
            project: c.own.project.clone(),
            folder: c.folder.clone(),
            file: path.to_string_lossy().into_owned(),
            env_file: c.env_file.clone(),
            service: c.own.service.clone(),
            stop: stop_seconds(kind),
        };
        let out = Run::new(DOCKER, start.compose(&["config", "--hash", &c.own.service]).unwrap_or_default()).timeout(60).run();
        let hash = out.stdout.lines().find_map(|l| l.strip_prefix(&c.own.service)).map(str::trim).unwrap_or_default().to_string();
        if !out.ok() || hash.is_empty() || hash != c.hash {
            return Err("own-problem-differs".into());
        }
        let image = Run::new(DOCKER, ["image", "inspect", "--format", "{{.Id}}", c.image.as_str()]).timeout(30).run();
        if image.stdout.trim() != c.image_id {
            return Err("own-problem-image".into());
        }
        start
    } else {
        Start::Restart { container: c.name.clone(), stop: stop_seconds(kind) }
    };
    let before = read_settings(&path, shared_is_fine(kind, &start))?;
    if before.is_none() && !matches!(place, Place::Own { .. }) {
        return Err("own-problem-file".into());
    }
    let after = own_service::apply(kind, &c.own, &place, before.as_deref().unwrap_or_default(), values)?;
    Ok(Prepared {
        info: OwnServiceInfo {
            container: c.name.clone(),
            project: c.own.project.clone(),
            file: path.to_string_lossy().into_owned(),
            problem: None,
        },
        path,
        before,
        after,
        start,
    })
}

/// Why the image of a container cannot be changed.
fn service_problem(c: &ContainerInfo) -> Option<String> {
    let problem = if !c.running {
        "own-problem-stopped"
    } else if c.own.config_files.is_empty() || c.own.project.is_empty() || c.own.service.is_empty() {
        "own-problem-no-project"
    } else if c.own.config_files.len() > 1 {
        "own-problem-several-files"
    } else {
        return None;
    };
    Some(problem.into())
}

/// What an installation's services are, the user's own and the manager's:
/// whether a value could be put in, and their images. Reads only.
pub fn look(o: &ncm_api::Observed, container: &str) -> (Option<OwnServiceInfo>, Option<OwnServiceInfo>, Vec<ncm_api::ServiceImage>) {
    let uses = [OwnKind::Redis, OwnKind::Database].map(|k| own_service::used(k, &o.system_config, "", container));
    if uses.iter().all(Option::is_none) {
        return (None, None, Vec::new());
    }
    let all = if Path::new(DOCKER).exists() { containers() } else { Vec::new() };
    let images = [(OwnKind::Redis, &uses[0]), (OwnKind::Database, &uses[1])]
        .iter()
        .filter_map(|(kind, used)| {
            let c = find(*kind, used.as_ref()?, &all)?;
            Some(ncm_api::ServiceImage {
                service: if *kind == OwnKind::Redis { ncm_api::ServiceKind::Cache } else { ncm_api::ServiceKind::Database },
                container: c.name.clone(),
                image: c.image.clone(),
                managed: c.managed,
                auto_upgrade: c.auto_upgrade,
                problem: service_problem(c),
            })
        })
        .collect();
    let [redis, database] = [(OwnKind::Redis, &uses[0]), (OwnKind::Database, &uses[1])].map(|(kind, used)| {
        let Some(c) = find(kind, used.as_ref()?, &all) else {
            // Said, so that nobody looks for a button that cannot be there.
            return Some(OwnServiceInfo { problem: Some("own-problem-not-found".into()), ..OwnServiceInfo::default() });
        };
        if c.managed {
            return None;
        }
        // Any value shows whether the way is open.
        let sample: Values = match kind {
            OwnKind::Redis => vec![("maxmemory".into(), "512mb".into())],
            OwnKind::Database => vec![("max_connections".into(), "300".into())],
        };
        Some(match prepare(kind, c, &sample) {
            Ok(p) => p.info,
            Err(e) => OwnServiceInfo {
                container: c.name.clone(),
                project: c.own.project.clone(),
                file: String::new(),
                problem: Some(if e.starts_with("own-problem-") { e } else { "own-problem-file".into() }),
            },
        })
    });
    (redis, database, images)
}

struct ServicePrepared {
    container: String,
    path: PathBuf,
    before: String,
    after: String,
    start: Start,
    /// The image now: its name and id.
    current: String,
    current_id: String,
    image: String,
}

impl ServicePrepared {
    fn digest(&self) -> String {
        let mut h = Sha256::new();
        for part in [self.path.to_string_lossy().as_bytes(), self.before.as_bytes(), self.after.as_bytes(), self.image.as_bytes()] {
            h.update((part.len() as u64).to_le_bytes());
            h.update(part);
        }
        hex::encode(h.finalize())
    }
}

/// Another image for the container of an installation's database or Redis,
/// the user's own or the manager's: the Compose file names it, and Compose
/// confirms that the file describes the container that runs now.
fn service_prepare(kind: OwnKind, used: &RedisUse, image: &str) -> Result<ServicePrepared, String> {
    let all = containers();
    let c = find(kind, used, &all).ok_or("own-problem-missing")?;
    if let Some(problem) = service_problem(c) {
        return Err(problem);
    }
    let path = std::fs::canonicalize(&c.own.config_files[0]).map_err(|_| "own-problem-file")?;
    let before = read_settings(&path, false)?.ok_or("own-problem-file")?;
    let start = Start::Recreate {
        container: c.name.clone(),
        project: c.own.project.clone(),
        folder: c.folder.clone(),
        file: path.to_string_lossy().into_owned(),
        env_file: c.env_file.clone(),
        service: c.own.service.clone(),
        stop: stop_seconds(kind),
    };
    let out = Run::new(DOCKER, start.compose(&["config", "--hash", &c.own.service]).unwrap_or_default()).timeout(60).run();
    let hash = out.stdout.lines().find_map(|l| l.strip_prefix(&c.own.service)).map(str::trim).unwrap_or_default().to_string();
    if !out.ok() || hash.is_empty() || hash != c.hash {
        return Err("own-problem-differs".into());
    }
    let after = if image == c.image { before.clone() } else { own_service::set_image(&before, &c.own.service, &c.image, image)? };
    Ok(ServicePrepared {
        container: c.name.clone(),
        path,
        before,
        after,
        start,
        current: c.image.clone(),
        current_id: c.image_id.clone(),
        image: image.to_string(),
    })
}

pub fn service_preview(kind: OwnKind, used: &RedisUse, image: &str) -> Result<Value, String> {
    let p = service_prepare(kind, used, image)?;
    let file = p.path.to_string_lossy().into_owned();
    serde_json::to_value(OwnChange {
        container: p.container.clone(),
        diff: if p.before == p.after { String::new() } else { own_service::shown_diff(&p.before, &p.after, &file) },
        file,
        digest: p.digest(),
    })
    .map_err(|e| e.to_string())
}

fn image_id(image: &str) -> String {
    Run::new(DOCKER, ["image", "inspect", "--format", "{{.Id}}", image]).timeout(30).run().stdout.trim().to_string()
}

/// Loads the image, then starts the container with it. If it does not come
/// up, the file and the image name go back and it starts as before.
pub fn service_apply(kind: OwnKind, used: &RedisUse, image: &str, digest: &str, backup: &str, undo: bool) -> Result<Value, String> {
    use base64::Engine;
    let p = service_prepare(kind, used, image)?;
    if p.digest() != digest {
        return Err("own-changed".into());
    }
    // First the image: if it cannot be loaded, nothing has changed.
    let pull = Run::new(DOCKER, ["pull", image]).timeout(1800).run();
    if !pull.ok() {
        return Err(format!("service-pull-failed: {}", ncm_core::secrets::mask_and_tail(&pull.text(), 600)));
    }
    if p.before == p.after && image_id(image) == p.current_id {
        return Ok(json!({ "changed": false }));
    }
    let back = ImageBack { reference: p.current.clone(), id: p.current_id.clone() };
    if undo {
        files::backup_own(
            backup,
            Undo {
                path: p.path.to_string_lossy().into_owned(),
                before: Some(base64::engine::general_purpose::STANDARD.encode(&p.before)),
                after: sha(&p.after),
                start: p.start.clone(),
                image: Some(back.clone()),
            },
        )?;
    }
    let write = if p.before == p.after { Ok(()) } else { put(&p.path, Some(p.after.as_bytes())) };
    if let Err(e) = write.and_then(|()| p.start.run_with(true)) {
        put(&p.path, Some(p.before.as_bytes()))?;
        // The same name may point to the new image by now.
        let _ = Run::new(DOCKER, ["tag", back.id.as_str(), back.reference.as_str()]).timeout(30).run();
        return match p.start.run_with(true) {
            Ok(()) => Err(format!("own-reverted: {}", e.trim_start_matches("own-failed: "))),
            Err(_) => Err(e),
        };
    }
    Ok(json!({ "changed": true, "container": p.container, "image": image }))
}

/// The change as a preview.
pub fn preview(kind: OwnKind, used: &RedisUse, values: &Values) -> Result<Value, String> {
    let all = containers();
    let p = prepare(kind, find_own(kind, used, &all)?, values)?;
    let before = p.before.clone().unwrap_or_default();
    serde_json::to_value(OwnChange {
        container: p.info.container.clone(),
        file: p.info.file.clone(),
        diff: if before == p.after { String::new() } else { own_service::shown_diff(&before, &p.after, &p.info.file) },
        digest: p.digest(),
    })
    .map_err(|e| e.to_string())
}

/// Writes a file where it stands: owner, mode and DSM's access list stay.
fn write_in_place(path: &Path, text: &[u8]) -> Result<(), String> {
    let nofollow = i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or_default();
    let mut f = std::fs::OpenOptions::new().write(true).custom_flags(nofollow).open(path).map_err(|e| format!("write: {e}"))?;
    f.set_len(0).and_then(|()| f.write_all(text)).and_then(|()| f.sync_all()).map_err(|e| format!("write: {e}"))
}

fn put(path: &Path, text: Option<&[u8]>) -> Result<(), String> {
    match text {
        None => std::fs::remove_file(path).map_err(|e| e.to_string()),
        Some(t) if path.exists() => write_in_place(path, t),
        Some(t) => files::write_file(path, t, 0o644, 0, 0),
    }
}

/// Puts the values in and starts the service again. Only what the preview
/// showed is written: `digest` names it.
pub fn apply(kind: OwnKind, used: &RedisUse, values: &Values, digest: &str, backup: &str) -> Result<Value, String> {
    use base64::Engine;
    let all = containers();
    let p = prepare(kind, find_own(kind, used, &all)?, values)?;
    if p.digest() != digest {
        return Err("own-changed".into());
    }
    if p.before.as_deref() == Some(p.after.as_str()) {
        return Ok(json!({ "changed": false }));
    }
    files::backup_own(
        backup,
        Undo {
            path: p.info.file.clone(),
            before: p.before.as_ref().map(|b| base64::engine::general_purpose::STANDARD.encode(b)),
            after: sha(&p.after),
            start: p.start.clone(),
            image: None,
        },
    )?;
    let tried = put(&p.path, Some(p.after.as_bytes())).and_then(|()| p.start.run());
    if let Err(e) = tried {
        // As it was: the file first, then the service with it.
        put(&p.path, p.before.as_deref().map(str::as_bytes))?;
        return match p.start.run() {
            Ok(()) => Err(format!("own-reverted: {}", e.trim_start_matches("own-failed: "))),
            Err(_) => Err(e),
        };
    }
    Ok(json!({ "changed": true, "container": p.info.container }))
}

/// Takes the values out again, if the file is as the manager left it.
pub fn undo(u: &Undo) -> Result<(), String> {
    use base64::Engine;
    let path = Path::new(&u.path);
    // The same file was taken when it was written.
    let now = read_settings(path, matches!(u.start, Start::Restart { .. }))?.unwrap_or_default();
    if sha(&now) != u.after {
        return Err("own-changed-since".into());
    }
    let before = u.before.as_ref().map(|b| base64::engine::general_purpose::STANDARD.decode(b)).transpose().map_err(|e| e.to_string())?;
    put(path, before.as_deref())?;
    if let Some(back) = &u.image {
        let _ = Run::new(DOCKER, ["tag", back.id.as_str(), back.reference.as_str()]).timeout(30).run();
    }
    u.start.run_with(u.image.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_undo_waits_as_long_as_the_change_did() {
        let start = Start::Restart { container: "cache".into(), stop: stop_seconds(OwnKind::Redis) };
        let kept: Start = serde_json::from_value(serde_json::to_value(&start).unwrap()).unwrap();
        assert_eq!(kept, start);
        // Written before 0.6.15: without a time, so the longest one.
        let old: Start = serde_json::from_value(json!({ "how": "restart", "container": "cache" })).unwrap();
        assert_eq!(old, Start::Restart { container: "cache".into(), stop: 180 });
    }
}
