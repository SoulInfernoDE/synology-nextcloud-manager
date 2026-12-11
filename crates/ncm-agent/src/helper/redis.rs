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
use ncm_core::protocol::InstanceRef;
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
    if c.policy.as_deref().unwrap_or("noeviction") == "noeviction" {
        notes.push("redis-note-noeviction".into());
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

/// All Redis servers of the NAS.
pub fn sources() -> Result<Value, String> {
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
        });
    }
    // Redis containers: the manager's own (by label) and others.
    let out = Run::new("/usr/local/bin/docker", ["ps", "-a", "--format", "{{json .}}"]).timeout(30).run();
    for line in out.stdout.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let image = v.get("Image").and_then(Value::as_str).unwrap_or_default();
        if !image.split(['/', ':']).any(|part| part == "redis" || part.starts_with("redis-")) {
            continue;
        }
        let name = v.get("Names").and_then(Value::as_str).unwrap_or_default().to_string();
        let labels = v.get("Labels").and_then(Value::as_str).unwrap_or_default();
        let mine = labels.split(',').any(|l| l == format!("{LABEL}=cache"));
        let running = v.get("State").and_then(Value::as_str) == Some("running");
        list.push(RedisCandidate {
            kind: if mine { RedisCandidateKind::ManagerContainer } else { RedisCandidateKind::Container },
            name,
            host: String::new(),
            port: 0,
            socket: String::new(),
            usable: mine,
            notes: if mine { Vec::new() } else { vec!["redis-note-foreign-container".into()] },
            version: None,
            running,
            password_set: mine,
            maxmemory: None,
            policy: None,
        });
    }
    serde_json::to_value(RedisSources { candidates: list, package_installed }).map_err(|e| e.to_string())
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
        for n in ["redis-note-no-password", "redis-note-noeviction", "redis-note-small", "redis-note-no-socket"] {
            assert!(notes.contains(&n.to_string()), "{n}");
        }
        // The manager's block at the end wins.
        let fixed = parse_conf(
            "maxmemory 64mb\n# BEGIN x\nunixsocket /var/packages/redis/var/redis.sock\nrequirepass abc\nmaxmemory 512mb\nmaxmemory-policy volatile-lru\n",
        );
        assert!(package_notes(&fixed).is_empty());
        assert_eq!(fixed.maxmemory, Some(512 << 20));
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
