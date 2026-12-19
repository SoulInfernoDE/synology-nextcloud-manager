//! Generated configuration. Pure functions: the same profile gives the same
//! text, so a plan can show exactly what will be written.
//!
//! Secrets never appear in generated text. It carries placeholders
//! (`@@NCM_SECRET:<name>@@`) that only the root helper fills in when it
//! writes the file; plans and diffs show the placeholder.

pub mod apache;
pub mod blocks;
pub mod cli_ini;
pub mod compose;
pub mod cron;
pub mod extension_list;
pub mod guard;
pub mod mariadb;
pub mod nextcloud;
pub mod nginx;
pub mod php;
pub mod redis;
pub mod sysctl;

/// Names of the secrets the helper keeps.
pub mod secret {
    pub const DB_ROOT: &str = "db_root_password";
    pub const DB_USER: &str = "db_password";
    pub const REDIS: &str = "redis_password";
    pub const SMTP: &str = "smtp_password";
    /// First password of the Docker image's automatic installation.
    pub const NC_INITIAL: &str = "nc_admin_initial";
    /// Password of an external Redis, given by the user.
    pub const REDIS_EXTERNAL: &str = "redis_external_password";
    pub const ALL: &[&str] = &[DB_ROOT, DB_USER, REDIS, SMTP, NC_INITIAL, REDIS_EXTERNAL];
}

pub const SECRET_PREFIX: &str = "@@NCM_SECRET:";
pub const SECRET_SUFFIX: &str = "@@";

/// Placeholder for a secret.
pub fn secret(name: &str) -> String {
    format!("{SECRET_PREFIX}{name}{SECRET_SUFFIX}")
}

/// Names of the secrets a text refers to.
pub fn secrets_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(SECRET_PREFIX) {
        let after = &rest[start + SECRET_PREFIX.len()..];
        let Some(end) = after.find(SECRET_SUFFIX) else { break };
        let name = &after[..end];
        if !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
        rest = &after[end + SECRET_SUFFIX.len()..];
    }
    out
}

/// Fills in the secrets. Unknown names stay as they are and are reported.
pub fn fill_secrets(text: &str, lookup: impl Fn(&str) -> Option<String>) -> Result<String, String> {
    let mut out = text.to_string();
    for name in secrets_in(text) {
        let value = lookup(&name).ok_or_else(|| name.clone())?;
        out = out.replace(&secret(&name), &value);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_round_trip() {
        let text = format!("a={} b={} c={}", secret("x"), secret("y"), secret("x"));
        assert_eq!(secrets_in(&text), vec!["x", "y"]);
        let filled = fill_secrets(&text, |n| Some(format!("<{n}>"))).unwrap();
        assert_eq!(filled, "a=<x> b=<y> c=<x>");
        assert_eq!(fill_secrets(&text, |_| None), Err("x".into()));
    }
}
