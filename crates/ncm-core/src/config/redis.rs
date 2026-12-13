//! Redis for Nextcloud: socket only, password, memory limit.

use ncm_api::{CacheKind, Profile, RuntimeKind};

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

/// The SynoCommunity package's configuration and the socket the manager
/// adds to it.
pub const PACKAGE_CONF: &str = "/var/packages/redis/var/redis.conf";
pub const PACKAGE_SOCKET: &str = "/var/packages/redis/var/redis.sock";

/// Where Nextcloud and PHP reach Redis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Host name, address or socket path.
    pub host: String,
    /// 0 with a socket.
    pub port: u16,
    /// Secret holding the password, if Redis wants one.
    pub secret: Option<&'static str>,
}

impl Target {
    pub fn is_socket(&self) -> bool {
        self.host.starts_with('/')
    }
}

/// Folder of the Redis socket of the manager's container.
pub fn socket_dir(p: &Profile) -> String {
    if p.cache.project.is_empty() { format!("{}/redis", p.paths.sockets) } else { format!("{}/sockets/redis", p.cache.project) }
}

/// The project that holds the Redis container.
pub fn container_project(p: &Profile) -> String {
    if p.cache.project.is_empty() { p.paths.project.clone() } else { p.cache.project.clone() }
}

/// Redis whose memory settings the manager writes: its own container or the
/// SynoCommunity package. A Redis of the user's own keeps its settings.
pub fn manager_sets_memory(p: &Profile) -> bool {
    matches!(p.cache.kind, CacheKind::RedisContainer | CacheKind::RedisPackage)
}

/// Whether Redis has any role at all.
pub fn in_use(p: &Profile) -> bool {
    p.cache.kind != CacheKind::ApcuOnly && (p.cache.local_in_redis || p.cache.distributed || p.cache.locking || sessions(p))
}

/// PHP sessions in Redis (only for Web Station; the container image
/// handles its own sessions).
pub fn sessions(p: &Profile) -> bool {
    p.php.sessions_in_redis && p.cache.kind != CacheKind::ApcuOnly && p.runtime.kind == RuntimeKind::Native
}

/// Where Redis is for this profile; `None` without Redis.
pub fn target(p: &Profile) -> Option<Target> {
    let native = p.runtime.kind == RuntimeKind::Native;
    match p.cache.kind {
        CacheKind::ApcuOnly => None,
        CacheKind::RedisContainer if native => {
            Some(Target { host: format!("{}/redis.sock", socket_dir(p)), port: 0, secret: Some(names::REDIS) })
        }
        CacheKind::RedisContainer => Some(Target { host: "redis".into(), port: 6379, secret: Some(names::REDIS) }),
        CacheKind::RedisPackage => Some(Target { host: PACKAGE_SOCKET.into(), port: 0, secret: Some(names::REDIS) }),
        CacheKind::RedisExternal => {
            let e = &p.cache.external;
            let secret = e.password.then_some(names::REDIS_EXTERNAL);
            if e.socket.is_empty() {
                Some(Target { host: e.host.clone(), port: e.port, secret })
            } else {
                Some(Target { host: e.socket.clone(), port: 0, secret })
            }
        }
    }
}

/// What Nextcloud gets as `redis` system config.
pub fn nextcloud_redis_config(p: &Profile) -> Option<serde_json::Value> {
    let t = target(p)?;
    let mut v = serde_json::json!({
        "host": t.host,
        "port": t.port,
        "timeout": 0.0,
        "read_timeout": 0.0,
        "dbindex": p.cache.dbindex,
    });
    if let Some(name) = t.secret {
        v["password"] = serde_json::json!(secret(name));
    }
    Some(v)
}

/// The manager's block in the SynoCommunity package's `redis.conf`: a
/// socket for PHP, a password, a memory limit that fits Nextcloud and a
/// policy that throws out old keys instead of refusing writes. Later lines
/// win in `redis.conf`, so the block goes at the end.
pub fn package_block(p: &Profile) -> String {
    let c = &p.cache;
    let mut out = String::new();
    out.push_str(&format!("unixsocket {PACKAGE_SOCKET}\nunixsocketperm 777\n"));
    out.push_str(&format!("requirepass {}\n", secret(names::REDIS)));
    out.push_str(&format!("maxmemory {}\n", c.maxmemory));
    out.push_str(&format!("maxmemory-policy {}\n", c.maxmemory_policy));
    out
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
        assert!(c.contains("maxmemory-policy noeviction"));
    }

    #[test]
    fn docker_listens_in_the_project_network() {
        let c = redis_conf(&Profile::default(), None);
        assert!(c.contains("bind * -::*"));
        assert!(c.contains("port 6379"));
    }

    #[test]
    fn nextcloud_gets_the_socket() {
        let mut p = Profile::default();
        p.paths.sockets = "/s".into();
        let v = nextcloud_redis_config(&p).unwrap();
        assert_eq!(v["port"], 0);
        assert_eq!(v["host"], "/s/redis/redis.sock");
        assert_eq!(v["password"], "@@NCM_SECRET:redis_password@@");
    }

    #[test]
    fn targets_follow_the_source() {
        let mut p = Profile::default();
        p.cache.project = "/volume1/docker/nc-redis".into();
        assert_eq!(target(&p).unwrap().host, "/volume1/docker/nc-redis/sockets/redis/redis.sock");
        p.cache.kind = CacheKind::RedisPackage;
        assert_eq!(target(&p).unwrap().host, PACKAGE_SOCKET);
        p.cache.kind = CacheKind::RedisExternal;
        p.cache.external = ncm_api::RedisEndpoint { host: "192.0.2.50".into(), port: 6380, socket: String::new(), password: true };
        let t = target(&p).unwrap();
        assert_eq!((t.host.as_str(), t.port, t.secret), ("192.0.2.50", 6380, Some(names::REDIS_EXTERNAL)));
        p.cache.external.password = false;
        assert!(nextcloud_redis_config(&p).unwrap().get("password").is_none());
        p.cache.kind = CacheKind::ApcuOnly;
        assert!(target(&p).is_none() && !in_use(&p));
    }

    #[test]
    fn package_block_sets_socket_password_and_eviction() {
        let b = package_block(&Profile::default());
        assert!(b.contains("unixsocket /var/packages/redis/var/redis.sock"));
        assert!(b.contains("requirepass @@NCM_SECRET:redis_password@@"));
        assert!(b.contains("maxmemory-policy noeviction"));
    }
}
