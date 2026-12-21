//! Redis on the NAS: which servers exist, which one Nextcloud may use, and a
//! connection test the way Nextcloud connects.
//!
//! DSM runs its own Redis for the web interface (`synocached`, socket
//! `/run/synocached.sock`), and Virtual Machine Manager brings another one.
//! Both belong to DSM: they are flushed, restarted and changed by DSM
//! updates, and a full cache there breaks DSM itself. They are shown but
//! never offered.

use std::path::Path;

use ncm_api::{RedisCandidate, RedisCandidateKind, RedisSources};
use ncm_core::config::compose::LABEL;
use ncm_core::protocol::{InstanceRef, RedisUse};
use serde_json::{Value, json};

use super::exec::Run;
use super::{files, observe};

const PACKAGE_DIR: &str = "/var/packages/redis";

/// Effective values of a `redis.conf` (later lines win).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ConfValues {
    pub port: Option<u16>,
    pub bind: Option<String>,
    pub socket: Option<String>,
    pub password: bool,
    pub maxmemory: Option<u64>,
    pub policy: Option<String>,
}

pub fn parse_conf(text: &str) -> ConfValues {
    let mut v = ConfValues::default();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('#') || l.is_empty() {
            continue;
        }
        let mut words = l.split_whitespace();
        let key = words.next().unwrap_or_default().to_ascii_lowercase();
        let rest: Vec<&str> = words.collect();
        let first = rest.first().copied().unwrap_or_default();
        match key.as_str() {
            "port" => v.port = first.parse().ok(),
            "bind" => v.bind = Some(rest.join(" ")),
            "unixsocket" => v.socket = Some(first.to_string()),
            "requirepass" => v.password = !first.is_empty() && first != "\"\"",
            "maxmemory" => v.maxmemory = parse_bytes(first),
            "maxmemory-policy" => v.policy = Some(first.to_string()),
            _ => {}
        }
    }
    v
}

fn parse_bytes(text: &str) -> Option<u64> {
    let t = text.to_ascii_lowercase();
    let (num, mult) = if let Some(n) = t.strip_suffix("gb") {
        (n, 1u64 << 30)
    } else if let Some(n) = t.strip_suffix("mb") {
        (n, 1 << 20)
    } else if let Some(n) = t.strip_suffix("kb") {
        (n, 1 << 10)
    } else if let Some(n) = t.strip_suffix('g') {
        (n, 1_000_000_000)
    } else if let Some(n) = t.strip_suffix('m') {
        (n, 1_000_000)
    } else if let Some(n) = t.strip_suffix('k') {
        (n, 1_000)
    } else {
        (t.as_str(), 1)
    };
    num.parse::<u64>().ok().map(|n| n * mult)
}

/// What the notes of the SynoCommunity package say about its settings.
pub fn package_notes(c: &ConfValues) -> Vec<String> {
    let mut notes = Vec::new();
    if !c.password {
        notes.push("redis-note-no-password".into());
    }
    if c.maxmemory.is_some_and(|m| m > 0 && m < 128 << 20) {
        notes.push("redis-note-small".into());
    }
    if c.socket.is_none() {
        notes.push("redis-note-no-socket".into());
    }
    notes
}

/// Classifies a `redis-server` process by its program and command line.
pub fn classify(exe: &str, cmdline: &str) -> RedisCandidateKind {
    if cmdline.contains("synocached") {
        RedisCandidateKind::DsmInternal
    } else if exe.contains("/Virtualization/") || cmdline.contains("/Virtualization/") {
        RedisCandidateKind::VirtualMachineManager
    } else if exe.contains("/@appstore/redis/") || exe.starts_with("/var/packages/redis/") {
        RedisCandidateKind::Package
    } else {
        RedisCandidateKind::Other
    }
}

fn in_container(pid: &str) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/cgroup")).is_ok_and(|c| c.contains("docker") || c.contains("containerd"))
}

fn processes() -> Vec<(String, String, String)> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    let mut out = Vec::new();
    for e in entries.filter_map(Result::ok) {
        let pid = e.file_name().to_string_lossy().into_owned();
        if !pid.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(raw) = std::fs::read(format!("/proc/{pid}/cmdline")) else { continue };
        let cmdline = String::from_utf8_lossy(&raw).replace('\0', " ").trim().to_string();
        if !cmdline.contains("redis-server") || in_container(&pid) {
            continue;
        }
        let exe = std::fs::read_link(format!("/proc/{pid}/exe")).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        out.push((pid, exe, cmdline));
    }
    out
}

fn version_of(bin: &str) -> Option<String> {
    let out = Run::new(bin, ["--version"]).timeout(10).run();
    out.stdout.split_whitespace().find_map(|w| w.strip_prefix("v=")).map(str::to_string)
}

/// What `docker inspect` says about a container, as far as it matters here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ContainerInfo {
    pub(super) name: String,
    pub(super) image: String,
    /// Id of the image the container was made from.
    pub(super) image_id: String,
    pub(super) managed: bool,
    pub(super) running: bool,
    /// `MARIADB_AUTO_UPGRADE` is set: the image upgrades the data at the start.
    pub(super) auto_upgrade: bool,
    /// Compose's hash of the settings the container was made with.
    pub(super) hash: String,
    /// Folder of the Compose project, and its file of variables if named.
    pub(super) folder: String,
    pub(super) env_file: Option<String>,
    pub(super) own: ncm_core::own_service::OwnContainer,
    project: String,
    service: String,
    /// Folders and files of the NAS the container sees, links resolved.
    mounts: Vec<String>,
    /// Ports published on the NAS for Redis' port 6379 or MariaDB's 3306.
    ports: Vec<u16>,
    addresses: Vec<String>,
}

impl ContainerInfo {
    fn from_inspect(c: &Value) -> Self {
        let text = |p: &str| c.pointer(p).and_then(Value::as_str).unwrap_or_default().to_string();
        let label = |l: &str| c.pointer("/Config/Labels").and_then(|v| v.get(l)).and_then(Value::as_str).unwrap_or_default().to_string();
        let list = |p: &str| c.pointer(p).and_then(Value::as_array).cloned().unwrap_or_default();
        Self {
            name: text("/Name").trim_start_matches('/').to_string(),
            image: text("/Config/Image"),
            image_id: text("/Image"),
            managed: matches!(label(LABEL).as_str(), "cache" | "database"),
            hash: label("com.docker.compose.config-hash"),
            folder: label("com.docker.compose.project.working_dir"),
            env_file: Some(label("com.docker.compose.project.environment_file")).filter(|f| !f.is_empty()),
            own: ncm_core::own_service::OwnContainer {
                entrypoint: list("/Config/Entrypoint").iter().filter_map(Value::as_str).map(str::to_string).collect(),
                command: list("/Config/Cmd").iter().filter_map(Value::as_str).map(str::to_string).collect(),
                workdir: text("/Config/WorkingDir"),
                binds: list("/Mounts")
                    .iter()
                    .filter(|m| m.get("Type").and_then(Value::as_str) == Some("bind"))
                    .filter_map(|m| Some((m.get("Source")?.as_str()?.to_string(), m.get("Destination")?.as_str()?.to_string())))
                    .collect(),
                project: label("com.docker.compose.project"),
                service: label("com.docker.compose.service"),
                config_files: label("com.docker.compose.project.config_files")
                    .split(',')
                    .filter(|f| !f.is_empty())
                    .map(str::to_string)
                    .collect(),
            },
            running: text("/State/Status") == "running",
            auto_upgrade: list("/Config/Env").iter().filter_map(Value::as_str).any(|e| {
                e.split_once('=')
                    .is_some_and(|(k, v)| k == "MARIADB_AUTO_UPGRADE" && matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            }),
            project: label("com.docker.compose.project"),
            service: label("com.docker.compose.service"),
            mounts: list("/Mounts").iter().filter_map(|m| m.get("Source").and_then(Value::as_str)).map(real_path).collect(),
            ports: ["6379", "3306"]
                .iter()
                .flat_map(|port| list(&format!("/NetworkSettings/Ports/{port}~1tcp")))
                .filter_map(|p| p.get("HostPort").and_then(Value::as_str).and_then(|p| p.parse().ok()))
                .collect(),
            addresses: c
                .pointer("/NetworkSettings/Networks")
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|n| n.values())
                .filter_map(|n| n.get("IPAddress").and_then(Value::as_str))
                .filter(|a| !a.is_empty())
                .map(str::to_string)
                .collect(),
        }
    }

    pub(super) fn is_redis(&self) -> bool {
        self.image.split(['/', ':', '@']).any(|part| matches!(part, "redis" | "valkey") || part.starts_with("redis-"))
    }

    pub(super) fn is_database(&self) -> bool {
        self.image.split(['/', ':', '@']).any(|part| part == "mariadb" || part == "mysql")
    }
}

pub(super) fn containers() -> Vec<ContainerInfo> {
    let docker = "/usr/local/bin/docker";
    let ps = Run::new(docker, ["ps", "-a", "--format", "{{.Names}}"]).timeout(30).run();
    ps.stdout
        .lines()
        .map(str::trim)
        .filter(|n| ncm_core::protocol::valid_container(n))
        .filter_map(|name| {
            let out = Run::new(docker, ["inspect", "--type", "container", name]).timeout(30).run();
            serde_json::from_str::<Value>(&out.stdout).ok()?.get(0).map(ContainerInfo::from_inspect)
        })
        .collect()
}

/// The path with links resolved (shares and `/var/services` are links).
fn real_path(path: &str) -> String {
    std::fs::canonicalize(path).map_or_else(|_| path.to_string(), |p| p.to_string_lossy().into_owned())
}

pub(super) fn resolved(u: &RedisUse) -> RedisUse {
    RedisUse { host: if u.host.starts_with('/') { real_path(&u.host) } else { u.host.clone() }, ..u.clone() }
}

fn is_loopback(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// Which Redis (or database) container an installation reaches at its
/// configured address; `port` is the service's own:
/// - a socket lies in a folder the container mounts (the closest wins),
/// - a port of the NAS is published by the container,
/// - for an installation in a container, the name is the container's or its
///   service's in the same Compose project.
pub(super) fn container_of(u: &RedisUse, app: Option<&ContainerInfo>, redis: &[&ContainerInfo], port: u16) -> Option<usize> {
    if u.host.starts_with('/') {
        let below = |mount: &str| u.host == mount || u.host.strip_prefix(mount).is_some_and(|rest| rest.starts_with('/'));
        return redis
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.mounts.iter().filter(|m| below(m)).map(String::len).max().map(|len| (len, c.running, i)))
            .max_by_key(|(len, running, i)| (*len, *running, std::cmp::Reverse(*i)))
            .map(|(_, _, i)| i);
    }
    if u.container.is_empty() {
        return redis.iter().position(|c| {
            (is_loopback(&u.host) && c.running && c.ports.contains(&u.port)) || (u.port == port && c.addresses.contains(&u.host))
        });
    }
    redis
        .iter()
        .position(|c| c.name == u.host || app.is_some_and(|a| !a.project.is_empty() && a.project == c.project && c.service == u.host))
}

/// Tags of an official image on Docker Hub, read without an account: the
/// newest ones and those whose name contains one of `names`.
pub fn image_tags(repo: ncm_core::images::Repo, names: &[String]) -> Result<Value, String> {
    let base = format!("https://hub.docker.com/v2/namespaces/library/repositories/{}/tags?page_size=100", repo.name());
    let mut found: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for (n, url) in std::iter::once(base.clone()).chain(names.iter().map(|name| format!("{base}&name={name}"))).enumerate() {
        // A page is larger than the output the helper usually keeps: curl
        // limits it itself, and its time limit ends it.
        let out = std::process::Command::new("/usr/bin/curl")
            .args(["-fsS", "--proto", "=https", "--max-time", "15", "--max-filesize", "4000000", url.as_str()])
            .stdin(std::process::Stdio::null())
            .output();
        let Some(out) = out.ok().filter(|o| o.status.success()) else {
            // Without the first answer the others will not come either.
            if n == 0 {
                return Err("hub-unreachable".into());
            }
            continue;
        };
        let page: Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("hub-answer: {e}"))?;
        for t in page.get("results").and_then(Value::as_array).into_iter().flatten() {
            let name = t.get("name").and_then(Value::as_str).unwrap_or_default();
            let digest = t
                .get("digest")
                .and_then(Value::as_str)
                .filter(|d| !d.is_empty())
                .or_else(|| t.pointer("/images/0/digest").and_then(Value::as_str))
                .unwrap_or_default();
            if ncm_core::images::valid_tag(name) && !digest.is_empty() {
                found.insert(name.to_string(), digest.to_string());
            }
        }
    }
    let tags: Vec<ncm_core::images::HubTag> = found.into_iter().map(|(name, digest)| ncm_core::images::HubTag { name, digest }).collect();
    serde_json::to_value(tags).map_err(|e| e.to_string())
}

/// Keeps the password from `config.php` for a Redis of the user's own.
pub fn take_password(i: &InstanceRef) -> Result<Value, String> {
    let name = ncm_core::config::secret::REDIS_EXTERNAL;
    if files::secret(name).is_some() {
        return Ok(json!({ "stored": true, "new": false }));
    }
    let out = observe::occ(i, &["config:system:get".into(), "redis".into(), "password".into()], 60);
    let value = out.stdout.trim_end_matches(['\r', '\n']);
    if !out.ok() || value.is_empty() {
        return Err("redis-password-missing".into());
    }
    // Never part of an answer or a log, not even when it cannot be used.
    if !ncm_core::protocol::valid_secret_value(name, value) {
        return Err("redis-password-invalid".into());
    }
    files::set_secret(name, value).map_err(|e| e.to_string())?;
    Ok(json!({ "stored": true, "new": true }))
}

/// All Redis servers of the NAS and which installation uses which.
pub fn sources(uses: &[RedisUse]) -> Result<Value, String> {
    let mut list: Vec<RedisCandidate> = Vec::new();
    let package_installed = Path::new(PACKAGE_DIR).exists();
    let mut package_seen = false;
    for (_, exe, cmdline) in processes() {
        let kind = classify(&exe, &cmdline);
        let socket = cmdline.split_whitespace().find_map(|w| w.strip_prefix("unixsocket:")).unwrap_or_default().to_string();
        match kind {
            RedisCandidateKind::Package => package_seen = true,
            RedisCandidateKind::DsmInternal | RedisCandidateKind::VirtualMachineManager => list.push(RedisCandidate {
                kind,
                name: if kind == RedisCandidateKind::DsmInternal { "synocached".into() } else { "Virtual Machine Manager".into() },
                host: String::new(),
                port: 0,
                socket,
                usable: false,
                notes: vec![if kind == RedisCandidateKind::DsmInternal { "redis-note-dsm-internal" } else { "redis-note-vmm" }.into()],
                version: None,
                running: true,
                password_set: false,
                maxmemory: None,
                policy: None,
                used_by: Vec::new(),
                project: String::new(),
            }),
            _ => list.push(RedisCandidate {
                kind,
                name: exe.rsplit('/').next().unwrap_or("redis-server").to_string(),
                host: String::new(),
                port: 0,
                socket,
                usable: false,
                notes: vec!["redis-note-other".into()],
                version: None,
                running: true,
                password_set: false,
                maxmemory: None,
                policy: None,
                used_by: Vec::new(),
                project: String::new(),
            }),
        }
    }
    if package_installed {
        let conf = files::read_nofollow(Path::new(ncm_core::config::redis::PACKAGE_CONF));
        let c = parse_conf(&conf);
        list.push(RedisCandidate {
            kind: RedisCandidateKind::Package,
            name: "redis".into(),
            host: if c.bind.is_some() || c.port.is_some() { "127.0.0.1".into() } else { String::new() },
            port: c.port.unwrap_or(6379),
            socket: c.socket.clone().unwrap_or_default(),
            usable: true,
            notes: package_notes(&c),
            version: version_of(&format!("{PACKAGE_DIR}/target/bin/redis-server")),
            running: package_seen,
            password_set: c.password,
            maxmemory: c.maxmemory,
            policy: c.policy.clone(),
            used_by: Vec::new(),
            project: String::new(),
        });
    }
    // Redis containers: the manager's own (by label) and others.
    let all = containers();
    let redis: Vec<&ContainerInfo> = all.iter().filter(|c| c.is_redis()).collect();
    let mut used: Vec<Vec<&RedisUse>> = vec![Vec::new(); redis.len()];
    for u in uses {
        let app = all.iter().find(|c| !u.container.is_empty() && c.name == u.container);
        if let Some(i) = container_of(&resolved(u), app, &redis, 6379) {
            used[i].push(u);
        } else if let Some(c) = list.iter_mut().find(|c| c.kind == RedisCandidateKind::Package)
            && u.container.is_empty()
            && (!c.socket.is_empty() && c.socket == u.host || is_loopback(&u.host) && u.port == c.port)
        {
            c.used_by.push(u.name.clone());
        }
    }
    for (c, used) in redis.iter().zip(used) {
        let in_use = used.first();
        list.push(RedisCandidate {
            kind: if c.managed { RedisCandidateKind::ManagerContainer } else { RedisCandidateKind::Container },
            name: c.name.clone(),
            // Where the installation reaches it.
            host: in_use.filter(|u| !u.host.starts_with('/')).map(|u| u.host.clone()).unwrap_or_default(),
            port: in_use.filter(|u| !u.host.starts_with('/')).map_or(0, |u| u.port),
            socket: in_use.filter(|u| u.host.starts_with('/')).map(|u| u.host.clone()).unwrap_or_default(),
            usable: c.managed || in_use.is_some(),
            notes: match (c.managed, in_use.is_some()) {
                (true, _) => Vec::new(),
                (false, true) => vec!["redis-note-own-container".into()],
                (false, false) => vec!["redis-note-foreign-container".into()],
            },
            version: None,
            running: c.running,
            password_set: c.managed,
            maxmemory: None,
            policy: None,
            used_by: used.iter().map(|u| u.name.clone()).collect(),
            project: c.project.clone(),
        });
    }
    serde_json::to_value(RedisSources { candidates: list, package_installed, package_source: super::feeds::synocommunity_added() })
        .map_err(|e| e.to_string())
}

/// PHP that connects like Nextcloud and prints `NCM-REDIS:PONG`.
fn check_script(host: &str, port: u16, password: Option<&str>, dbindex: u32) -> String {
    let q = |s: &str| format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"));
    let auth = password.map(|p| format!("$r->auth({});", q(p))).unwrap_or_default();
    format!(
        "<?php\ntry {{ $r = new Redis(); $r->connect({}, {port}, 5.0); {auth} $r->select({dbindex}); $p = $r->ping(); echo 'NCM-REDIS:', ($p === true || $p === '+PONG' || $p === 'PONG') ? 'PONG' : 'NO'; }} catch (Throwable $e) {{ echo 'NCM-REDIS:ERR ', get_class($e), ' ', $e->getMessage(); }}\n",
        q(host)
    )
}

/// Connects to Redis as the installation's PHP and answers `PONG`.
pub fn check(i: &InstanceRef, host: &str, port: u16, secret: Option<&str>, dbindex: u32) -> Result<Value, String> {
    let password = match secret {
        Some(name) => Some(files::secret(name).ok_or_else(|| format!("secret-missing: {name}"))?),
        None => None,
    };
    let out = observe::php_stdin(i, &check_script(host, port, password.as_deref(), dbindex), 30);
    let text = out.stdout.clone();
    match text.split_once("NCM-REDIS:").map(|(_, r)| r.trim()) {
        Some("PONG") => Ok(json!({ "pong": true })),
        Some(other) => Err(format!("redis-unreachable: {}", ncm_core::secrets::mask_and_shorten(other, 300))),
        None => Err(format!("redis-unreachable: {}", ncm_core::secrets::mask_and_shorten(&out.text(), 300))),
    }
}

/// Restarts the SynoCommunity Redis package and waits until it runs.
pub fn restart_package() -> Result<Value, String> {
    let out = Run::new("/usr/syno/bin/synopkg", ["restart", "redis"]).timeout(120).run();
    if !out.ok() {
        return Err(format!("package-restart-failed: {}", ncm_core::secrets::mask_and_shorten(&out.text(), 300)));
    }
    Ok(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_defaults_get_notes() {
        let c = parse_conf("bind 127.0.0.1 -::1\nport 6379\nmaxmemory 64mb\n# requirepass foobared\n");
        let notes = package_notes(&c);
        for n in ["redis-note-no-password", "redis-note-small", "redis-note-no-socket"] {
            assert!(notes.contains(&n.to_string()), "{n}");
        }
        // The manager's block at the end wins.
        let fixed = parse_conf(
            "maxmemory 64mb\n# BEGIN x\nunixsocket /var/packages/redis/var/redis.sock\nrequirepass abc\nmaxmemory 512mb\nmaxmemory-policy volatile-lru\n",
        );
        assert!(package_notes(&fixed).is_empty());
        assert_eq!(fixed.maxmemory, Some(512 << 20));
    }

    fn inspect(name: &str, project: &str, service: &str, source: &str, port: &str) -> ContainerInfo {
        ContainerInfo::from_inspect(&json!({
            "Name": format!("/{name}"),
            "Config": { "Image": "redis:latest", "Labels": { "com.docker.compose.project": project, "com.docker.compose.service": service } },
            "State": { "Status": "running" },
            "Mounts": [{ "Type": "bind", "Source": source, "Destination": "/run/redis" }],
            "NetworkSettings": {
                "Ports": { "6379/tcp": if port.is_empty() { Value::Null } else { json!([{ "HostIp": "0.0.0.0", "HostPort": port }]) } },
                "Networks": { "default": { "IPAddress": "172.20.0.5" } }
            }
        }))
    }

    #[test]
    fn finds_the_container_an_installation_uses() {
        let forge = inspect("forge_redis", "forge", "redis", "/volume9/docker/forge/redis", "");
        let cloud = inspect("cloud_redis", "cloud-stack", "cache", "/volume9/docker/cloud-stack/sockets/redis", "");
        let tcp = inspect("other_redis", "other", "redis", "/volume9/docker/other", "6390");
        assert!(cloud.is_redis() && !cloud.managed && cloud.running);
        let all = [&forge, &cloud, &tcp];
        let at = |host: &str, port: u16| RedisUse { name: "cloud".into(), host: host.into(), port, container: String::new() };
        let sock = "/volume9/docker/cloud-stack/sockets/redis/redis.sock";
        assert_eq!(container_of(&at(sock, 0), None, &all, 6379), Some(1));
        // The closest folder wins when another container sees the parent.
        let parent = inspect("backup_redis", "x", "redis", "/volume9/docker", "");
        assert_eq!(container_of(&at(sock, 0), None, &[&parent, &cloud], 6379), Some(1));
        // Names only resemble each other.
        assert_eq!(container_of(&at("/volume9/docker/forge/redis-2/redis.sock", 0), None, &all, 6379), None);
        assert_eq!(container_of(&at("127.0.0.1", 6390), None, &all, 6379), Some(2));
        assert_eq!(container_of(&at("127.0.0.1", 6379), None, &all, 6379), None);
        // In containers the service name counts within the same project.
        let app = ContainerInfo { name: "other-app-1".into(), project: "other".into(), ..ContainerInfo::default() };
        let inside = RedisUse { container: "other-app-1".into(), ..at("redis", 6379) };
        assert_eq!(container_of(&inside, Some(&app), &all, 6379), Some(2));
    }

    #[test]
    fn dsm_redis_is_never_a_candidate() {
        assert_eq!(
            classify("/usr/bin/redis-server", "/usr/bin/redis-server unixsocket:/run/synocached.sock"),
            RedisCandidateKind::DsmInternal
        );
        assert_eq!(
            classify("/volume1/@appstore/Virtualization/bin/redis-server", "redis-server 127.0.0.1:6380"),
            RedisCandidateKind::VirtualMachineManager
        );
        assert_eq!(classify("/volume1/@appstore/redis/bin/redis-server", "redis-server 127.0.0.1:6379"), RedisCandidateKind::Package);
    }

    #[test]
    fn the_script_quotes_its_values() {
        let s = check_script("/run/redis/redis.sock", 0, Some("a'b"), 3);
        assert!(s.contains("'a\\'b'") && s.contains("select(3)"));
    }
}
