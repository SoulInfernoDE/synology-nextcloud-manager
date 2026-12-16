//! Finding Nextcloud installations: Web Station services, the `web` share
//! and containers.

use std::path::Path;

use ncm_api::InstanceKind;
use ncm_core::protocol::InstanceRef;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::exec::Run;
use super::{observe, webstation};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Found {
    pub instance: InstanceRef,
    pub name: String,
    /// Web Station service or compose project.
    pub origin: String,
}

fn is_nextcloud(dir: &Path) -> bool {
    dir.join("occ").is_file() && dir.join("config/config.php").is_file() && dir.join("version.php").is_file()
}

/// The newest PHP that can run `occ` here.
fn php_for(webroot: &str) -> Option<String> {
    let mut versions: Vec<String> = std::fs::read_dir("/usr/local/bin")
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter_map(|n| {
            n.strip_prefix("php")
                .filter(|v| v.len() >= 2 && v.chars().all(|c| c.is_ascii_digit()))
                .map(|v| format!("{}.{}", &v[..1], &v[1..]))
        })
        .collect();
    versions.sort_by(|a, b| ncm_core::templates::version_cmp(b, a));
    for v in versions {
        let i = InstanceRef { kind: InstanceKind::Native, path: webroot.into(), container: String::new(), php: v.clone() };
        let out = observe::occ(&i, &["status".into(), "--output=json".into()], 30);
        if out.stdout.contains("\"installed\"") {
            return Some(v);
        }
    }
    None
}

fn name_of(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

pub fn discover(roots: &[String]) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut add_native = |root: &str, origin: String, php_hint: Option<String>, found: &mut Vec<Found>| {
        let Ok(real) = std::fs::canonicalize(root) else { return };
        let real = real.to_string_lossy().into_owned();
        if seen.contains(&real) || !is_nextcloud(Path::new(&real)) || !ncm_core::validate::valid_volume_path(&real) {
            return;
        }
        seen.push(real.clone());
        let php = php_hint.or_else(|| php_for(&real)).unwrap_or_default();
        found.push(Found {
            instance: InstanceRef { kind: InstanceKind::Native, path: real.clone(), container: String::new(), php },
            name: name_of(&real),
            origin,
        });
    };
    // Web Station services first: they know the PHP profile.
    let profiles = webstation::php_profiles();
    for s in webstation::services() {
        let hint = s
            .php_profile_uuid
            .as_ref()
            .and_then(|u| profiles.iter().find(|p| p.get("uuid").and_then(Value::as_str) == Some(u)))
            .and_then(|p| p.get("backend").and_then(Value::as_u64))
            .and_then(backend_version);
        add_native(&s.root, format!("web-station:{}", s.id), hint, &mut found);
    }
    // Folders the user named, and the folders right below them.
    for root in roots {
        add_native(root, "named".into(), None, &mut found);
        if let Ok(entries) = std::fs::read_dir(root) {
            for e in entries.filter_map(Result::ok).filter(|e| e.path().is_dir()) {
                add_native(&e.path().to_string_lossy(), "named".into(), None, &mut found);
            }
        }
    }
    // The web share, two levels deep.
    for volume in observe::volumes() {
        let web = format!("{volume}/web");
        add_native(&web, "web-share".into(), None, &mut found);
        if let Ok(entries) = std::fs::read_dir(&web) {
            for e in entries.filter_map(Result::ok) {
                let p = e.path();
                if p.is_dir() && !p.ends_with("@eaDir") {
                    add_native(&p.to_string_lossy(), "web-share".into(), None, &mut found);
                    if let Ok(sub) = std::fs::read_dir(&p) {
                        for s in sub.filter_map(Result::ok).filter(|s| s.path().is_dir()) {
                            add_native(&s.path().to_string_lossy(), "web-share".into(), None, &mut found);
                        }
                    }
                }
            }
        }
    }
    found.extend(containers());
    found
}

/// PHP version of a Web Station backend number, from the PHP packages' `meta.json`.
fn backend_version(backend: u64) -> Option<String> {
    let entries = std::fs::read_dir("/var/packages").ok()?;
    entries.filter_map(Result::ok).find_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let version = name.strip_prefix("PHP")?.to_string();
        let meta: Value = serde_json::from_str(&std::fs::read_to_string(e.path().join("target/misc/meta.json")).ok()?).ok()?;
        (meta.get("id").and_then(Value::as_u64) == Some(backend)).then_some(version)
    })
}

fn containers() -> Vec<Found> {
    let docker = "/usr/local/bin/docker";
    if !Path::new(docker).exists() {
        return Vec::new();
    }
    let ps = Run::new(docker, ["ps", "-a", "--format", "{{.Names}}"]).timeout(30).run();
    let mut out = Vec::new();
    for name in ps.stdout.lines().map(str::trim).filter(|n| ncm_core::protocol::valid_container(n)) {
        let inspect = Run::new(docker, ["inspect", name]).timeout(30).run();
        let Some(c) = serde_json::from_str::<Value>(&inspect.stdout).ok().and_then(|v| v.get(0).cloned()) else { continue };
        let image = c.pointer("/Config/Image").and_then(Value::as_str).unwrap_or_default();
        let aio = image.contains("nextcloud/all-in-one") || image.contains("nextcloud-releases/all-in-one");
        let mounts = c.get("Mounts").and_then(Value::as_array).cloned().unwrap_or_default();
        let html = mounts
            .iter()
            .find(|m| m.get("Destination").and_then(Value::as_str) == Some("/var/www/html"))
            .and_then(|m| m.get("Source"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let nextcloud_image = image.starts_with("nextcloud") || image.contains("/nextcloud") || image.contains("linuxserver/nextcloud");
        if !(aio && image.contains("mastercontainer") || name.contains("mastercontainer") || nextcloud_image && html.is_some()) {
            continue;
        }
        if aio && !(image.contains("mastercontainer") || name.contains("mastercontainer")) {
            continue;
        }
        let project_dir = c.pointer("/Config/Labels/com.docker.compose.project.working_dir").and_then(Value::as_str).map(str::to_string);
        let path = project_dir.clone().or(html.clone()).unwrap_or_default();
        if !ncm_core::validate::valid_volume_path(&path) {
            continue;
        }
        let kind = if aio { InstanceKind::Aio } else { InstanceKind::Docker };
        out.push(Found {
            instance: InstanceRef { kind, path: path.clone(), container: name.to_string(), php: String::new() },
            name: name.to_string(),
            origin: project_dir.map_or_else(|| "container".into(), |_| "compose".into()),
        });
    }
    out
}
