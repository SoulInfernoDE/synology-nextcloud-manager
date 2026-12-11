//! Accounts, Synology's Web API as root, and small system lookups.

use super::exec::{Run, json_after_logs};

/// uid and gid of an account from `/etc/passwd`.
pub fn user(name: &str) -> Option<(u32, u32)> {
    let text = std::fs::read_to_string("/etc/passwd").ok()?;
    text.lines().find_map(|line| {
        let f: Vec<&str> = line.split(':').collect();
        (f.len() >= 4 && f[0] == name).then(|| Some((f[2].parse().ok()?, f[3].parse().ok()?)))?
    })
}

/// gid of a group from `/etc/group`.
pub fn group(name: &str) -> Option<u32> {
    let text = std::fs::read_to_string("/etc/group").ok()?;
    text.lines().find_map(|line| {
        let f: Vec<&str> = line.split(':').collect();
        (f.len() >= 3 && f[0] == name).then(|| f[2].parse().ok())?
    })
}

/// Name of a uid.
pub fn user_name(uid: u32) -> Option<String> {
    let text = std::fs::read_to_string("/etc/passwd").ok()?;
    text.lines().find_map(|line| {
        let f: Vec<&str> = line.split(':').collect();
        (f.len() >= 3 && f[2].parse::<u32>().ok() == Some(uid)).then(|| f[0].to_string())
    })
}

/// Members of a group (from `/etc/group`).
pub fn group_members(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string("/etc/group").unwrap_or_default();
    text.lines()
        .find(|l| l.split(':').next() == Some(name))
        .and_then(|l| l.split(':').nth(3))
        .map(|m| m.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect())
        .unwrap_or_default()
}

/// Calls DSM's Web API locally as the system administrator.
pub fn webapi(api: &str, method: &str, version: u32, params: &[(&str, serde_json::Value)]) -> Result<serde_json::Value, String> {
    let mut args = vec!["--exec".to_string(), format!("api={api}"), format!("method={method}"), format!("version={version}")];
    for (k, v) in params {
        let value = match v {
            serde_json::Value::String(s) => serde_json::to_string(s).unwrap_or_default(),
            other => other.to_string(),
        };
        args.push(format!("{k}={value}"));
    }
    let out = Run::new("/usr/syno/bin/synowebapi", args).timeout(300).run();
    let json = json_after_logs(&out.stdout)
        .or_else(|| json_after_logs(&out.text()))
        .ok_or_else(|| format!("no answer from {api}.{method}: {}", tail(&out.text())))?;
    if json.get("success").and_then(serde_json::Value::as_bool) == Some(true) {
        Ok(json.get("data").cloned().unwrap_or(serde_json::Value::Null))
    } else {
        let code = json.pointer("/error/code").map(ToString::to_string).unwrap_or_default();
        Err(format!("{api}.{method} error {code}"))
    }
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().rev().take(5).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join(" | ")
}

/// The real path of a share (`web` → `/volume1/web`).
pub fn share_path(name: &str) -> Option<String> {
    let out = Run::new("/usr/syno/sbin/synoshare", ["--get", name]).timeout(20).run();
    out.stdout.lines().find_map(|l| {
        let l = l.trim();
        l.strip_prefix("Path .......[").and_then(|r| r.strip_suffix(']')).map(str::to_string)
    })
}

/// A share-relative root (`web/nextcloud`) for Web Station from an absolute path.
pub fn share_relative(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/volume")?;
    let (_, rel) = rest.split_once('/')?;
    Some(rel.to_string())
}

/// Reads `/etc.defaults/VERSION` style `key="value"` files.
pub fn kv_file(path: &str) -> std::collections::BTreeMap<String, String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_roots() {
        assert_eq!(share_relative("/volume1/web/nextcloud").as_deref(), Some("web/nextcloud"));
        assert_eq!(share_relative("/volume12/a").as_deref(), Some("a"));
        assert_eq!(share_relative("/etc"), None);
    }

    #[test]
    fn root_exists() {
        assert_eq!(user("root").map(|u| u.0), Some(0));
    }
}
