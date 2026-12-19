//! Facts about the NAS for templates and checks.

use std::path::Path;

use ncm_api::{SystemFacts, VolumeInfo};

use super::observe::volumes;
use super::sys::kv_file;

pub fn facts() -> SystemFacts {
    let version = kv_file("/etc.defaults/VERSION");
    let dsm_version = format!(
        "{}.{}.{}-{}{}",
        version.get("major").map_or("", String::as_str),
        version.get("minor").map_or("", String::as_str),
        version.get("micro").map_or("0", String::as_str),
        version.get("buildnumber").map_or("", String::as_str),
        version.get("smallfixnumber").filter(|s| *s != "0").map(|s| format!(" Update {s}")).unwrap_or_default(),
    );
    let meminfo = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let memory_mb = meminfo
        .lines()
        .find(|l| l.starts_with("MemTotal:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|kb| kb.parse::<u64>().ok())
        .map_or(0, |kb| kb / 1024);
    let cpu_cores = std::thread::available_parallelism().map_or(1, |n| u32::try_from(n.get()).unwrap_or(1));
    let timezone = std::fs::read_link("/etc/localtime")
        .ok()
        .and_then(|p| p.to_string_lossy().split("zoneinfo/").nth(1).map(str::to_string))
        .unwrap_or_default();
    let mut php_versions: Vec<String> = std::fs::read_dir("/usr/local/bin")
        .map(|d| {
            d.filter_map(Result::ok)
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .filter_map(|n| {
                    n.strip_prefix("php")
                        .filter(|v| v.len() == 2 && v.chars().all(|c| c.is_ascii_digit()))
                        .map(|v| format!("{}.{}", &v[..1], &v[1..]))
                })
                .collect()
        })
        .unwrap_or_default();
    php_versions.sort_by(|a, b| ncm_core::templates::version_cmp(a, b));
    let php_backends = php_versions.iter().filter_map(|v| Some((v.clone(), super::webstation::php_backend(v)?))).collect();
    let php_packages =
        php_versions.iter().filter_map(|v| Some((v.clone(), kv_file(&format!("/var/packages/PHP{v}/INFO")).remove("version")?))).collect();
    let installed = |pkg: &str| Path::new(&format!("/var/packages/{pkg}/enabled")).exists();
    let interfaces: Vec<String> = std::fs::read_dir("/sys/class/net")
        .map(|d| {
            let mut v: Vec<String> = d
                .filter_map(Result::ok)
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .filter(|n| {
                    n != "lo"
                        && !n.starts_with("docker")
                        && !n.starts_with("veth")
                        && !n.starts_with("br-")
                        && !n.starts_with("sit")
                        && !n.starts_with("tun")
                        && real_interface(n)
                })
                .collect();
            v.sort();
            v
        })
        .unwrap_or_default();
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let volumes = volumes()
        .into_iter()
        .map(|v| {
            let filesystem = mounts.lines().find_map(|l| {
                let f: Vec<&str> = l.split_whitespace().collect();
                (f.len() > 2 && f[1] == v).then(|| f[2].to_string())
            });
            let (free_bytes, total_bytes) =
                rustix::fs::statvfs(v.as_str()).map_or((0, 0), |s| (s.f_bavail * s.f_frsize, s.f_blocks * s.f_frsize));
            VolumeInfo { path: v, filesystem: filesystem.unwrap_or_default(), free_bytes, total_bytes, ssd: false }
        })
        .collect();
    let (timezone_label, timezone_group) = dsm_zone_group(&timezone);
    let (dsm_https_port, external_address) = dsm_addresses();
    let model = std::fs::read_to_string("/proc/sys/kernel/syno_hw_version").unwrap_or_default().trim().to_string();
    SystemFacts {
        dsm_version,
        model,
        arch: std::env::consts::ARCH.into(),
        memory_mb,
        cpu_cores,
        timezone,
        php_versions,
        php_backends,
        php_packages,
        web_station: installed("WebStation"),
        container_manager: installed("ContainerManager") || installed("Docker"),
        apache24: installed("Apache2.4"),
        redis_package: installed("redis"),
        mariadb10_package: installed("MariaDB10"),
        interfaces,
        volumes,
        timezone_label,
        timezone_group,
        timezone_rules: Default::default(),
        dsm_https_port,
        external_address,
    }
}

/// DSM's HTTPS port and the host name it is reached at from the internet:
/// the one set for external access, the one of DSM's own domain, or DDNS.
fn dsm_addresses() -> (u16, String) {
    let ask = |api: &str, method: &str, version: u32| super::sys::webapi(api, method, version, &[]).unwrap_or_default();
    let text = |v: &serde_json::Value, p: &str| v.pointer(p).and_then(|x| x.as_str()).unwrap_or_default().trim().to_string();
    let web = ask("SYNO.Core.Web.DSM", "get", 2);
    let port = web.get("https_port").and_then(serde_json::Value::as_u64).and_then(|p| u16::try_from(p).ok()).unwrap_or(5001);
    let set = text(&ask("SYNO.Core.Web.DSM.External", "get", 1), "/hostname");
    let domain = if web.get("enable_custom_domain").and_then(serde_json::Value::as_bool) == Some(true) {
        text(&web, "/fqdn")
    } else {
        String::new()
    };
    let mut host = [set, domain].into_iter().find(|h| !h.is_empty()).unwrap_or_default();
    if host.is_empty() {
        let records = ask("SYNO.Core.DDNS.Record", "list", 1);
        host = records
            .get("records")
            .and_then(|r| r.as_array())
            .into_iter()
            .flatten()
            .filter(|r| r.get("enable").and_then(serde_json::Value::as_bool) != Some(false))
            .find_map(|r| r.get("hostname").and_then(|h| h.as_str()).filter(|h| !h.is_empty()).map(str::to_string))
            .unwrap_or_default();
    }
    // The port of the router, if DSM knows one (external access).
    let outside = kv_file("/etc/synoinfo.conf").get("external_port_dsm_https").and_then(|p| p.parse::<u16>().ok()).filter(|p| *p > 0);
    let address = if host.is_empty() || host.contains([':', '/']) { host } else { format!("{host}:{}", outside.unwrap_or(port)) };
    (port, ncm_core::pairing::base_address(&address).unwrap_or_default())
}

/// DSM's time zone group: its label and the IANA zones of its cities.
fn dsm_zone_group(primary: &str) -> (String, Vec<String>) {
    let key = std::fs::read_to_string("/etc/synoinfo.conf")
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix("timezone=").map(|v| v.trim_matches('"').to_string()))
        .unwrap_or_default();
    let table: serde_json::Value = std::fs::read_to_string("/usr/share/zoneinfo/Timezone/synotztable.json")
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let label = table.get(&key).and_then(|e| e.get("uistring")).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if primary.is_empty() {
        return (label, Vec::new());
    }
    let zones = ncm_core::tz::group_zones(&label, primary, crate::zones::exists);
    (label, zones)
}

/// A network interface Nextcloud may report on: a network card, or a
/// virtual one that is up (such as Open vSwitch's `ovs_eth0`). Open
/// vSwitch's internal `ovs-system` and entries without a state (such as
/// `syno_ovs_bonds`) are left out.
fn real_interface(name: &str) -> bool {
    let dir = Path::new("/sys/class/net").join(name);
    let Ok(state) = std::fs::read_to_string(dir.join("operstate")) else { return false };
    dir.join("device").exists() || state.trim() == "up"
}
