//! Redis for Nextcloud: socket only, password, memory limit.

use ncm_api::Profile;

use super::{secret, secret as names};

/// `redis.conf` for the container. With `socket_dir` Redis listens only on
/// the socket (`port 0`).
pub fn redis_conf(p: &Profile, socket_dir: Option<&str>) -> String {
    let c = &p.cache;
    let mut out = String::from("# Written by Manager for Nextcloud. Changes here are overwritten.\n");
    if let Some(dir) = socket_dir {
        out.push_str(&format!("port 0\nunixsocket {dir}/redis.sock\nunixsocketperm 777\n"));
    } else {
        // Docker: Redis is reached by name in the project network, which has
        // no published port; the password protects it.
        out.push_str("bind * -::*\nport 6379\n");
    }
    out.push_str("protected-mode yes\n");
    out.push_str(&format!("tcp-backlog {}\n", c.tcp_backlog));
    out.push_str(&format!("requirepass {}\n", secret(names::REDIS)));
    out.push_str(&format!("maxmemory {}\n", c.maxmemory));
    out.push_str(&format!("maxmemory-policy {}\n", c.maxmemory_policy));
    out.push_str("appendonly no\nsave \"\"\n");
    out.push_str("databases 16\ntimeout 0\ntcp-keepalive 300\n");
    out
}

/// What Nextcloud gets as `redis` system config.
pub fn nextcloud_redis_config(p: &Profile, socket: Option<&str>) -> serde_json::Value {
    let mut v = serde_json::json!({
        "timeout": 0.0,
        "read_timeout": 0.0,
        "dbindex": 0,
        "password": secret(names::REDIS),
    });
    match socket {
        Some(path) => {
            v["host"] = serde_json::json!(path);
            v["port"] = serde_json::json!(0);
        }
        None => {
            v["host"] = serde_json::json!(if p.runtime.kind == ncm_api::RuntimeKind::Docker { "redis" } else { "127.0.0.1" });
            v["port"] = serde_json::json!(6379);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_only_with_password() {
        let c = redis_conf(&Profile::default(), Some("/run/redis"));
        assert!(c.contains("port 0"));
        assert!(c.contains("unixsocket /run/redis/redis.sock"));
        assert!(c.contains("requirepass @@NCM_SECRET:redis_password@@"));
        assert!(c.contains("maxmemory-policy volatile-lru"));
    }

    #[test]
    fn docker_listens_in_the_project_network() {
        let c = redis_conf(&Profile::default(), None);
        assert!(c.contains("bind * -::*"));
        assert!(c.contains("port 6379"));
    }

    #[test]
    fn nextcloud_gets_the_socket() {
        let v = nextcloud_redis_config(&Profile::default(), Some("/s/redis.sock"));
        assert_eq!(v["port"], 0);
        assert_eq!(v["host"], "/s/redis.sock");
    }
}
