//! Kernel values in `/etc/sysctl.conf`.
//!
//! DSM applies `/etc.defaults/sysctl.conf` first and `/etc/sysctl.conf`
//! afterwards. The manager only adds its own keys in a managed block and
//! never copies Synology's defaults.

use std::collections::BTreeMap;

pub const FILE: &str = "/etc/sysctl.conf";

/// Keys the manager may set.
pub const ALLOWED: &[&str] = &[
    "vm.overcommit_memory",
    "net.core.somaxconn",
    "net.core.netdev_max_backlog",
    "net.ipv4.tcp_max_syn_backlog",
    "net.core.rmem_max",
    "net.core.wmem_max",
    "vm.swappiness",
    "fs.inotify.max_user_watches",
];

/// Body of the managed block.
pub fn block(values: &BTreeMap<String, String>) -> String {
    values
        .iter()
        .filter(|(k, _)| ALLOWED.contains(&k.as_str()))
        .map(|(k, v)| format!("{k} = {v}\n"))
        .collect()
}

/// Reads `key = value` lines.
pub fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.starts_with('#') || l.starts_with(';') {
                return None;
            }
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_string(), v.trim().to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_allowed_keys() {
        let mut v = BTreeMap::new();
        v.insert("vm.overcommit_memory".to_string(), "1".to_string());
        v.insert("kernel.core_pattern".to_string(), "x".to_string());
        assert_eq!(block(&v), "vm.overcommit_memory = 1\n");
        assert_eq!(parse("# c\nvm.swappiness=10\n")["vm.swappiness"], "10");
    }
}
