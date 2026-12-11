//! Container Manager projects.
//!
//! - Native installations get a project with MariaDB and Redis that only
//!   listen on Unix sockets in a shared folder (no network at all).
//! - Docker installations get the official Nextcloud image with a fixed
//!   major version, MariaDB and Redis in a project network.
//!
//! Passwords live in `.env` (readable by root only), never in the compose file.
//! Health checks really check: Redis with its password and a `PONG`, MariaDB
//! with its own `healthcheck.sh`; Nextcloud waits for a healthy database.

use ncm_api::{CacheKind, DatabaseKind, Profile, RuntimeKind};

use super::{secret, secret as names};

/// Label on every container the manager created.
pub const LABEL: &str = "io.github.soulinfernode.ncmanager";

/// Subnet of the project network of the Docker variant; its gateway is
/// the only trusted proxy.
pub const DOCKER_SUBNET: &str = "172.30.249.0/24";
pub const DOCKER_GATEWAY: &str = "172.30.249.1";

/// UID/GID of `mysql` in the MariaDB image and of `redis` in the Redis image.
pub const MARIADB_UID: u32 = 999;
pub const REDIS_UID: u32 = 999;
/// `www-data` in the Nextcloud image.
pub const WWW_DATA_UID: u32 = 33;

fn q(text: &str) -> String {
    // YAML double-quoted string.
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The compose file of the database project of a native installation.
pub fn native_services(p: &Profile) -> String {
    let mut out = format!("# Written by Manager for Nextcloud. Changes here are overwritten.\nname: {}\nservices:\n", project_name(p));
    if p.database.kind == DatabaseKind::MariadbContainer {
        out.push_str(&mariadb_service(p, true));
    }
    if p.cache.kind == CacheKind::RedisContainer && p.cache.project.is_empty() {
        out.push_str(&redis_service(p, true, &project_name(p)));
    }
    out
}

/// A project of its own for the Redis container, when the database project
/// belongs to someone else (adopted installations).
pub fn redis_project_services(p: &Profile) -> String {
    let name = folder_name(&p.cache.project);
    format!("# Written by Manager for Nextcloud. Changes here are overwritten.\nname: {name}\nservices:\n{}", redis_service(p, true, &name))
}

/// `.env` of the Redis project.
pub fn redis_env_file() -> String {
    format!("# Passwords for the containers. Readable by root only.\nREDIS_PASSWORD={}\n", secret(names::REDIS))
}

/// The one time zone of the installation for its containers: the
/// database's own, else the PHP zone.
pub fn zone(p: &Profile) -> String {
    if p.database.timezone.is_empty() { p.php.timezone.clone() } else { p.database.timezone.clone() }
}

/// Project name from the folder, as Container Manager does.
pub fn project_name(p: &Profile) -> String {
    folder_name(&p.paths.project)
}

fn folder_name(folder: &str) -> String {
    let name = folder.rsplit('/').next().unwrap_or("nextcloud");
    let clean: String =
        name.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    if clean.is_empty() { "nextcloud".into() } else { clean }
}

fn mariadb_service(p: &Profile, socket_only: bool) -> String {
    let mut s = format!(
        "  mariadb:\n    image: {}\n    container_name: {}-mariadb\n    restart: unless-stopped\n    labels:\n      {LABEL}: \"database\"\n",
        q(&p.database.image),
        project_name(p)
    );
    s.push_str("    env_file: .env\n    environment:\n");
    s.push_str(&format!(
        "      MARIADB_DATABASE: {}\n      MARIADB_USER: {}\n      MARIADB_AUTO_UPGRADE: \"1\"\n",
        q(&p.database.name),
        q(&p.database.user)
    ));
    if !zone(p).is_empty() {
        s.push_str(&format!("      TZ: {}\n", q(&zone(p))));
    }
    s.push_str("    volumes:\n");
    s.push_str(&format!("      - {}\n", q(&format!("{}:/var/lib/mysql", p.paths.database))));
    s.push_str("      - ./conf/mariadb.cnf:/etc/mysql/conf.d/zz-nextcloud-manager.cnf:ro\n");
    s.push_str(&format!("      - {}\n", q(&format!("{}:/backups", p.paths.backups))));
    if socket_only {
        s.push_str(&format!("      - {}\n", q(&format!("{}/mysqld:/run/mysqld", p.paths.sockets))));
        s.push_str("    network_mode: none\n");
        // `--connect` tests TCP and fails on purpose with skip_networking;
        // the InnoDB test runs over the socket.
        s.push_str(
            "    healthcheck:\n      test: [\"CMD\", \"healthcheck.sh\", \"--su-mysql\", \"--no-connect\", \"--innodb_initialized\"]\n",
        );
    } else {
        s.push_str("    networks: [nextcloud]\n");
        s.push_str("    healthcheck:\n      test: [\"CMD\", \"healthcheck.sh\", \"--connect\", \"--innodb_initialized\"]\n");
    }
    s.push_str("      interval: 10s\n      timeout: 5s\n      retries: 10\n      start_period: 60s\n");
    s
}

fn redis_service(p: &Profile, socket_only: bool, project: &str) -> String {
    let mut s = format!(
        "  redis:\n    image: {}\n    container_name: {project}-redis\n    restart: unless-stopped\n    labels:\n      {LABEL}: \"cache\"\n",
        q(&p.cache.image),
    );
    s.push_str("    command: [\"redis-server\", \"/usr/local/etc/redis/redis.conf\"]\n");
    if !zone(p).is_empty() {
        s.push_str(&format!("    environment:\n      TZ: {}\n", q(&zone(p))));
    }
    s.push_str("    env_file: .env\n    volumes:\n      - ./conf/redis.conf:/usr/local/etc/redis/redis.conf:ro\n");
    if socket_only {
        s.push_str(&format!("      - {}\n", q(&format!("{}:/run/redis", super::redis::socket_dir(p)))));
        s.push_str("    network_mode: none\n");
        s.push_str(
            "    healthcheck:\n      test: [\"CMD-SHELL\", \"redis-cli -s /run/redis/redis.sock --no-auth-warning -a \\\"$$REDIS_PASSWORD\\\" ping | grep -q PONG\"]\n",
        );
    } else {
        s.push_str("    networks: [nextcloud]\n");
        s.push_str(
            "    healthcheck:\n      test: [\"CMD-SHELL\", \"redis-cli --no-auth-warning -a \\\"$$REDIS_PASSWORD\\\" ping | grep -q PONG\"]\n",
        );
    }
    s.push_str("      interval: 10s\n      timeout: 5s\n      retries: 10\n");
    if p.cache.tcp_backlog > 511 {
        s.push_str(&format!("    sysctls:\n      net.core.somaxconn: {}\n", p.cache.tcp_backlog));
    }
    s
}

/// The compose file of a Docker installation.
pub fn docker_services(p: &Profile, http_port: u16) -> String {
    let mut out = format!("# Written by Manager for Nextcloud. Changes here are overwritten.\nname: {}\nservices:\n", project_name(p));
    out.push_str(&format!(
        "  app:\n    image: {}\n    container_name: {}-app\n    restart: unless-stopped\n    labels:\n      {LABEL}: \"app\"\n",
        q(&p.runtime.image),
        project_name(p)
    ));
    out.push_str(&format!("    ports:\n      - \"127.0.0.1:{http_port}:80\"\n"));
    out.push_str("    env_file: .env\n    environment:\n");
    out.push_str(&format!(
        "      MYSQL_HOST: mariadb\n      MYSQL_DATABASE: {}\n      MYSQL_USER: {}\n",
        q(&p.database.name),
        q(&p.database.user)
    ));
    if p.cache.kind != CacheKind::ApcuOnly {
        out.push_str("      REDIS_HOST: redis\n");
    }
    let domains = if p.nextcloud.trusted_domains.is_empty() { p.hostname.clone() } else { p.nextcloud.trusted_domains.join(" ") };
    out.push_str(&format!("      NEXTCLOUD_TRUSTED_DOMAINS: {}\n", q(&domains)));
    out.push_str(&format!("      TRUSTED_PROXIES: {}\n", q(DOCKER_GATEWAY)));
    out.push_str("      OVERWRITEPROTOCOL: https\n");
    if !p.hostname.is_empty() {
        out.push_str(&format!("      OVERWRITEHOST: {}\n", q(&p.hostname)));
        out.push_str(&format!("      OVERWRITECLIURL: {}\n", q(&format!("https://{}", p.hostname))));
    }
    out.push_str(&format!("      PHP_MEMORY_LIMIT: {}\n", q(&p.php.memory_limit)));
    out.push_str(&format!("      PHP_UPLOAD_LIMIT: {}\n", q(&p.php.upload_max_filesize)));
    out.push_str("      APACHE_BODY_LIMIT: \"0\"\n");
    out.push_str("    volumes:\n");
    out.push_str(&format!("      - {}\n", q(&format!("{}:/var/www/html", p.paths.webroot))));
    out.push_str(&format!("      - {}\n", q(&format!("{}:/var/www/html/data", p.paths.data))));
    out.push_str("    depends_on:\n      mariadb:\n        condition: service_healthy\n");
    if p.cache.kind != CacheKind::ApcuOnly {
        out.push_str("      redis:\n        condition: service_healthy\n");
    }
    out.push_str("    networks: [nextcloud]\n");
    out.push_str(&mariadb_service(p, false));
    if p.cache.kind != CacheKind::ApcuOnly {
        out.push_str(&redis_service(p, false, &project_name(p)));
    }
    out.push_str(&format!(
        "networks:\n  nextcloud:\n    ipam:\n      config:\n        - subnet: {DOCKER_SUBNET}\n          gateway: {DOCKER_GATEWAY}\n"
    ));
    out
}

/// `.env` with the passwords as placeholders.
pub fn env_file(p: &Profile) -> String {
    let mut out = String::from("# Passwords for the containers. Readable by root only.\n");
    out.push_str(&format!("MARIADB_ROOT_PASSWORD={}\n", secret(names::DB_ROOT)));
    out.push_str(&format!("MARIADB_PASSWORD={}\n", secret(names::DB_USER)));
    if p.runtime.kind == RuntimeKind::Docker {
        out.push_str(&format!("MYSQL_PASSWORD={}\n", secret(names::DB_USER)));
    }
    if p.cache.kind == CacheKind::RedisContainer && p.cache.project.is_empty() {
        out.push_str(&format!("REDIS_PASSWORD={}\n", secret(names::REDIS)));
        if p.runtime.kind == RuntimeKind::Docker {
            out.push_str(&format!("REDIS_HOST_PASSWORD={}\n", secret(names::REDIS)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_project_has_no_network() {
        let c = native_services(&Profile::default());
        assert!(c.contains("network_mode: none"));
        assert!(!c.contains("ports:"));
        assert!(c.contains("grep -q PONG"));
        assert!(c.contains("--innodb_initialized"));
        assert!(!c.contains("PASSWORD="));
        assert!(c.contains("name: nextcloud-db"));
    }

    #[test]
    fn docker_project_waits_for_the_database() {
        let mut p = Profile::default();
        p.runtime.kind = RuntimeKind::Docker;
        p.hostname = "cloud.example.com".into();
        let c = docker_services(&p, 8081);
        assert!(c.contains("condition: service_healthy"));
        assert!(c.contains("127.0.0.1:8081:80"));
        assert!(c.contains("nextcloud:35-apache"));
        assert!(c.contains(DOCKER_GATEWAY));
        assert!(!c.contains(":latest"));
        let env = env_file(&p);
        assert!(env.contains("REDIS_HOST_PASSWORD=@@NCM_SECRET:redis_password@@"));
    }

    /// Every generated file must be valid YAML with the expected services.
    #[test]
    fn files_parse_as_yaml() {
        let mut docker = Profile::default();
        docker.runtime.kind = RuntimeKind::Docker;
        docker.paths.data = "/volume1/nc data/with \"quote\"".into();
        for (text, services) in [
            (native_services(&Profile::default()), vec!["mariadb", "redis"]),
            (docker_services(&docker, 8080), vec!["app", "mariadb", "redis"]),
        ] {
            let docs = yaml_rust2::YamlLoader::load_from_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
            let doc = &docs[0];
            for s in services {
                assert!(!doc["services"][s].is_badvalue(), "{s} missing in\n{text}");
                for v in doc["services"][s]["volumes"].as_vec().unwrap_or(&vec![]) {
                    assert!(v.as_str().is_some_and(|x| x.contains(":/")), "{v:?}");
                }
            }
        }
    }

    #[test]
    fn quoting() {
        assert_eq!(q("a\"b"), "\"a\\\"b\"");
    }
}
