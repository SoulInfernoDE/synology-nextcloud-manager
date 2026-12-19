//! Web Station through its Web API (as root via `synowebapi`).
//!
//! Facts (DSM 7.4, Web Station 4.3): a service `root` is share-relative
//! (`web/nextcloud`; `/volume1/...` gives error 1020), `description` must
//! not be empty (1001), and `apply_permission: true` is needed (1022 = the
//! group `http` needs read access to the folder and its parents).

use serde_json::{Value, json};

use super::sys::{share_path, webapi};

#[derive(Debug, Clone, Default)]
pub struct Service {
    pub id: String,
    pub root: String,
    pub backend_name: String,
    pub php_profile_uuid: Option<String>,
    pub php_profile_name: Option<String>,
    pub connect_timeout: u32,
    pub read_timeout: u32,
    pub send_timeout: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Portal {
    pub id: String,
    pub fqdn: String,
    pub https: bool,
    pub hsts: bool,
}

/// Absolute path of a service root.
fn absolute_root(root: &str) -> Option<String> {
    if root.starts_with("/volume") {
        return Some(root.to_string());
    }
    let rel = root.trim_start_matches('/');
    let (share, rest) = rel.split_once('/').unwrap_or((rel, ""));
    let base = share_path(share)?;
    Some(if rest.is_empty() { base } else { format!("{base}/{rest}") })
}

pub fn services() -> Vec<Service> {
    let Ok(data) = webapi("SYNO.WebStation.WebService.Service", "list", 1, &[]) else { return Vec::new() };
    let profiles = php_profiles();
    data.get("services")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|s| {
                    let root = s.get("root").and_then(Value::as_str)?;
                    let uuid = s
                        .pointer("/php/id")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .or_else(|| s.get("php").and_then(Value::as_str).map(str::to_string));
                    let name = uuid
                        .as_ref()
                        .and_then(|u| profiles.iter().find(|p| p.get("uuid").and_then(Value::as_str) == Some(u)))
                        .and_then(|p| p.get("profile_name"))
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    let t = s.get("type").and_then(Value::as_str).unwrap_or_default();
                    Some(Service {
                        id: s.get("id").and_then(Value::as_str)?.to_string(),
                        root: absolute_root(root)?,
                        backend_name: if t.starts_with("nginx") { "nginx".into() } else { "apache".into() },
                        php_profile_uuid: uuid,
                        php_profile_name: name,
                        connect_timeout: s.get("connect_timeout").and_then(Value::as_u64).unwrap_or(60) as u32,
                        read_timeout: s.get("read_timeout").and_then(Value::as_u64).unwrap_or(60) as u32,
                        send_timeout: s.get("send_timeout").and_then(Value::as_u64).unwrap_or(60) as u32,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn service_for_root(webroot: &str) -> Option<Service> {
    let real = std::fs::canonicalize(webroot).ok()?.to_string_lossy().into_owned();
    services().into_iter().find(|s| std::fs::canonicalize(&s.root).is_ok_and(|r| r.to_string_lossy() == real))
}

pub fn portals() -> Vec<(Portal, String)> {
    let Ok(data) = webapi("SYNO.WebStation.WebService.Portal", "list", 1, &[]) else { return Vec::new() };
    data.get("portals")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|p| {
                    let https = p.get("https_port").and_then(Value::as_array).is_some_and(|a| !a.is_empty());
                    Some((
                        Portal {
                            id: p.get("id").and_then(Value::as_str)?.to_string(),
                            fqdn: p.get("fqdn").and_then(Value::as_str).unwrap_or_default().to_string(),
                            https,
                            hsts: p.get("hsts").and_then(Value::as_bool).unwrap_or(false),
                        },
                        p.get("service").and_then(Value::as_str).unwrap_or_default().to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn portal_for_service(service: &str) -> Option<Portal> {
    portals().into_iter().find(|(_, s)| s == service).map(|(p, _)| p)
}

pub fn php_profiles() -> Vec<Value> {
    webapi("SYNO.WebStation.PHP.Profile", "list", 1, &[])
        .ok()
        .and_then(|d| d.get("profiles").and_then(Value::as_array).cloned())
        .unwrap_or_default()
}

pub fn php_profile(uuid: &str) -> Option<Value> {
    php_profiles().into_iter().find(|p| p.get("uuid").and_then(Value::as_str) == Some(uuid))
}

pub fn php_profile_by_name(name: &str) -> Option<Value> {
    php_profiles().into_iter().find(|p| p.get("profile_name").and_then(Value::as_str) == Some(name))
}

/// Adds or updates a profile; answers its uuid.
pub fn put_php_profile(profile: &Value) -> Result<String, String> {
    let mut p = profile.clone();
    if let Some(obj) = p.as_object_mut() {
        obj.remove("error");
        obj.remove("user");
        obj.remove("group");
    }
    let name = p.get("profile_name").and_then(Value::as_str).unwrap_or_default().to_string();
    let existing = p
        .get("uuid")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| php_profile_by_name(&name).and_then(|x| x.get("uuid").and_then(Value::as_str).map(str::to_string)));
    match existing {
        Some(uuid) => {
            p["uuid"] = json!(uuid);
            webapi("SYNO.WebStation.PHP.Profile", "update", 1, &[("profile", p)])?;
            Ok(uuid)
        }
        None => {
            webapi("SYNO.WebStation.PHP.Profile", "add", 1, &[("profile", p)])?;
            php_profile_by_name(&name)
                .and_then(|x| x.get("uuid").and_then(Value::as_str).map(str::to_string))
                .ok_or_else(|| "profile-missing".into())
        }
    }
}

/// Web Station's backend number of a PHP version: the `id` in the PHP
/// package's `misc/meta.json` (8.4 → 13).
pub fn php_backend(version: &str) -> Option<u32> {
    let (major, minor) = ncm_core::versions::major_minor(version)?;
    let text = std::fs::read_to_string(format!("/var/packages/PHP{major}.{minor}/target/misc/meta.json")).ok()?;
    let meta: Value = serde_json::from_str(&text).ok()?;
    meta.get("id").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

pub fn create_service(root: &str, backend: u32, php_profile: &str, display_name: &str, timeout: u32) -> Result<String, String> {
    let rel = super::sys::share_relative(root).ok_or("root")?;
    let id: String =
        crate::auth::random_token(12).chars().filter(char::is_ascii_alphanumeric).take(9).collect::<String>().to_ascii_lowercase();
    let kind = if backend == 0 { "nginx_php" } else { "apache_php" };
    let service = json!({
        "category": "WebStation",
        "backend": backend,
        "root": rel,
        "service": format!("SCRIPT_LANGUAGE-{id}"),
        "display_name": display_name,
        "description": "Nextcloud (Manager for Nextcloud)",
        "connect_timeout": timeout,
        "send_timeout": timeout,
        "read_timeout": timeout,
        "apply_permission": true,
        "type": kind,
        "php": { "id": php_profile },
    });
    let data = webapi("SYNO.WebStation.WebService.Service", "create", 1, &[("service", service)])?;
    data.as_str().map(str::to_string).or_else(|| service_for_root(root).map(|s| s.id)).ok_or_else(|| "service-missing".into())
}

pub fn service_timeouts(id: &str, timeout: u32) -> Result<(), String> {
    let data = webapi("SYNO.WebStation.WebService.Service", "list", 1, &[])?;
    let mut service = data
        .get("services")
        .and_then(Value::as_array)
        .and_then(|l| l.iter().find(|s| s.get("id").and_then(Value::as_str) == Some(id)).cloned())
        .ok_or("service-missing")?;
    for k in ["connect_timeout", "send_timeout", "read_timeout"] {
        service[k] = json!(timeout);
    }
    if let Some(o) = service.as_object_mut() {
        o.remove("status");
    }
    webapi("SYNO.WebStation.WebService.Service", "update", 1, &[("service", service)]).map(|_| ())
}

/// Gives a service another PHP profile (`apply_permission` is required, or
/// Web Station answers 1022).
pub fn service_php(id: &str, uuid: &str) -> Result<(), String> {
    let data = webapi("SYNO.WebStation.WebService.Service", "list", 1, &[])?;
    let mut service = data
        .get("services")
        .and_then(Value::as_array)
        .and_then(|l| l.iter().find(|s| s.get("id").and_then(Value::as_str) == Some(id)).cloned())
        .ok_or("service-missing")?;
    service["php"] = json!({ "id": uuid });
    service["apply_permission"] = json!(true);
    if let Some(o) = service.as_object_mut() {
        o.remove("status");
    }
    webapi("SYNO.WebStation.WebService.Service", "update", 1, &[("service", service)]).map(|_| ())
}

/// Removes a PHP profile (Web Station names the list `uuids`).
pub fn delete_php_profile(uuid: &str) -> Result<(), String> {
    webapi("SYNO.WebStation.PHP.Profile", "delete", 1, &[("uuids", json!([uuid]))]).map(|_| ())
}

/// Removes a portal (Web Station calls it `remove`, with `ids`).
pub fn remove_portal(id: &str) -> Result<(), String> {
    webapi("SYNO.WebStation.WebService.Portal", "remove", 1, &[("ids", json!([id]))]).map(|_| ())
}

/// Removes a service; its portals go first.
pub fn remove_service(id: &str) -> Result<(), String> {
    webapi("SYNO.WebStation.WebService.Service", "remove", 1, &[("ids", json!([id]))]).map(|_| ())
}

pub fn create_portal(service: &str, fqdn: &str, hsts: bool) -> Result<String, String> {
    let portal = json!({
        "fqdn": fqdn, "http_port": [80], "https_port": [443], "hsts": hsts, "acl": null,
        "error_page": "default", "enable": true, "type": "server", "service": service, "enable_log": false,
    });
    webapi("SYNO.WebStation.WebService.Portal", "create", 1, &[("portal", portal)])?;
    portal_for_service(service).map(|p| p.id).ok_or_else(|| "portal-missing".into())
}

pub fn portal_hsts(id: &str, hsts: bool) -> Result<(), String> {
    let data = webapi("SYNO.WebStation.WebService.Portal", "list", 1, &[])?;
    let mut portal = data
        .get("portals")
        .and_then(Value::as_array)
        .and_then(|l| l.iter().find(|p| p.get("id").and_then(Value::as_str) == Some(id)).cloned())
        .ok_or("portal-missing")?;
    portal["hsts"] = json!(hsts);
    if let Some(o) = portal.as_object_mut() {
        o.remove("status");
    }
    webapi("SYNO.WebStation.WebService.Portal", "update", 1, &[("portal", portal)]).map(|_| ())
}

/// The reverse proxy rule that leads to a port of this NAS: address, HSTS
/// and time limit.
pub fn reverse_proxy_to(port: u16) -> Option<Value> {
    let list = webapi("SYNO.Core.AppPortal.ReverseProxy", "list", 1, &[]).ok()?;
    let entry = list.get("entries").and_then(Value::as_array)?.iter().find(|e| leads_to(e, port)).cloned()?;
    Some(json!({
        "fqdn": entry.pointer("/frontend/fqdn").cloned().unwrap_or(Value::Null),
        "hsts": entry.pointer("/frontend/https/hsts").and_then(Value::as_bool).unwrap_or(false),
        "https": entry.pointer("/frontend/protocol").and_then(Value::as_u64) == Some(1),
        "timeout": entry.get("proxy_read_timeout").cloned().unwrap_or(Value::Null),
    }))
}

/// Removes the reverse proxy rules that lead to a port of this NAS;
/// answers how many.
pub fn remove_reverse_proxy_to(port: u16) -> Result<usize, String> {
    let list = webapi("SYNO.Core.AppPortal.ReverseProxy", "list", 1, &[])?;
    let ids: Vec<Value> = list
        .get("entries")
        .and_then(Value::as_array)
        .map(|l| l.iter().filter(|e| leads_to(e, port)).filter_map(|e| e.get("UUID").cloned()).collect())
        .unwrap_or_default();
    if !ids.is_empty() {
        webapi("SYNO.Core.AppPortal.ReverseProxy", "delete", 1, &[("uuids", json!(ids))])?;
    }
    Ok(ids.len())
}

fn leads_to(entry: &Value, port: u16) -> bool {
    entry.pointer("/backend/port").and_then(Value::as_u64) == Some(u64::from(port))
        && entry.pointer("/backend/fqdn").and_then(Value::as_str).is_some_and(|h| ["localhost", "127.0.0.1"].contains(&h))
}

/// A reverse proxy rule of DSM's login portal for the Docker variant; a
/// rule that already leads this address there is kept.
pub fn reverse_proxy(fqdn: &str, port: u16, timeout: u32, hsts: bool) -> Result<(), String> {
    let existing = webapi("SYNO.Core.AppPortal.ReverseProxy", "list", 1, &[])?;
    let same = existing.get("entries").and_then(Value::as_array).and_then(|l| {
        l.iter().find(|e| {
            e.pointer("/frontend/fqdn").and_then(Value::as_str) == Some(fqdn)
                && e.pointer("/frontend/port").and_then(Value::as_u64) == Some(443)
        })
    });
    if let Some(e) = same {
        return if leads_to(e, port) { Ok(()) } else { Err("reverse-proxy-exists".into()) };
    }
    let entry = json!({
        "description": format!("Nextcloud {fqdn}"),
        "proxy_connect_timeout": timeout, "proxy_read_timeout": timeout, "proxy_send_timeout": timeout,
        "proxy_http_version": 1, "proxy_intercept_errors": false,
        "frontend": { "acl": null, "fqdn": fqdn, "port": 443, "protocol": 1, "https": { "hsts": hsts } },
        "backend": { "fqdn": "localhost", "port": port, "protocol": 0 },
        "customize_headers": [
            { "name": "Upgrade", "value": "$http_upgrade" },
            { "name": "Connection", "value": "$connection_upgrade" },
        ],
    });
    webapi("SYNO.Core.AppPortal.ReverseProxy", "create", 1, &[("entry", entry)]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_roots_stay() {
        assert_eq!(absolute_root("/volume1/web/x").as_deref(), Some("/volume1/web/x"));
    }
}
