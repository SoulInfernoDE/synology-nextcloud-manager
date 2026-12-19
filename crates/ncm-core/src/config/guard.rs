//! Content guards for files that root reads or that root-started programs
//! interpret.
//!
//! The root helper writes only what passes these checks. Each guard is an
//! allowlist derived from what the generators of this module emit; anything
//! else is refused, even where it would be harmless. The helper runs every
//! guard twice: on the request (with placeholders in place of secrets) and
//! on the filled text right before it writes.
//!
//! Reasons name a line and a directive, never a value: the filled text may
//! carry secrets.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use super::{blocks, secret as names, sysctl};
use crate::protocol::{BlockFile, ManagedFile, WebStation};
use crate::validate::{is_inside, valid_volume_path};

/// Why a text was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Unsafe(pub String);

type Check = Result<(), Unsafe>;

fn refuse<T>(what: impl Into<String>) -> Result<T, Unsafe> {
    Err(Unsafe(what.into()))
}

fn at(line: usize, what: &str) -> Unsafe {
    Unsafe(format!("line {line}: {what}"))
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("static regex")
}

/// Stands in for a known secret placeholder while a text is checked.
const NEUTRAL: &str = "ncmsecretvalue";

/// Replaces the placeholders of known secrets with a plain word, so the
/// same checks hold before and after the helper fills them in.
pub fn neutral(text: &str) -> String {
    let mut out = text.to_string();
    for name in names::ALL {
        out = out.replace(&super::secret(name), NEUTRAL);
    }
    out
}

/// No control characters other than line feed and tab.
fn plain_text(text: &str) -> Check {
    if text.len() > 1 << 20 {
        return refuse("too large");
    }
    if let Some(n) = text.lines().position(|l| l.chars().any(|c| c.is_control() && c != '\t')) {
        return Err(at(n + 1, "control character"));
    }
    if text.contains('\r') {
        return refuse("carriage return");
    }
    Ok(())
}

/// The block markers must not appear inside a block body: a second end
/// marker would move lines out of the managed block.
fn no_markers(text: &str) -> Check {
    if let Some(n) = text.lines().position(|l| l.contains(blocks::BEGIN) || l.contains(blocks::END)) {
        return Err(at(n + 1, "block marker"));
    }
    Ok(())
}

// --------------------------------------------------------------- dispatch

/// Checks the content of a file the helper writes completely.
pub fn managed_file(file: &ManagedFile, text: &str) -> Check {
    plain_text(text)?;
    match file {
        ManagedFile::PhpCliIni { .. } => php_cli_ini(text),
        ManagedFile::NginxUserConf { .. } => nginx_user_conf(text),
        ManagedFile::Compose { .. } => compose_yaml(text),
        ManagedFile::ComposeEnv { .. } => compose_env(text),
        ManagedFile::MariadbCnf { .. } => mariadb_cnf(text),
        ManagedFile::RedisConf { .. } => redis_conf(text),
    }
}

/// Checks the body of a managed block.
pub fn block_file(file: BlockFile, body: &str) -> Check {
    plain_text(body)?;
    no_markers(body)?;
    match file {
        BlockFile::ApacheUserConf => apache_block(body),
        BlockFile::Sysctl => sysctl_block(body),
        BlockFile::Mariadb10Cnf => mariadb_cnf(body),
        BlockFile::RedisPackageConf => redis_package_block(body),
    }
}

/// The manager's block in the SynoCommunity package's `redis.conf`: only the
/// socket the manager adds, its permissions, a password and the memory
/// settings. Nothing that loads modules, renames commands or moves files.
pub fn redis_package_block(body: &str) -> Check {
    let password = re(r"^[A-Za-z0-9._~+-]{1,256}$");
    let memory = re(r"^[0-9]{1,15}([KkMmGg][Bb]?)?$");
    let policies =
        ["noeviction", "allkeys-lru", "volatile-lru", "allkeys-lfu", "volatile-lfu", "allkeys-random", "volatile-random", "volatile-ttl"];
    for (n, line) in neutral(body).lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let words: Vec<&str> = l.split_whitespace().collect();
        let args = &words[1..];
        let one = |f: &dyn Fn(&str) -> bool| args.len() == 1 && f(args[0]);
        let ok = match words[0].to_ascii_lowercase().as_str() {
            "unixsocket" => one(&|a| a == super::redis::PACKAGE_SOCKET),
            "unixsocketperm" => one(&|a| a.len() <= 4 && a.chars().all(|c| ('0'..='7').contains(&c))),
            "requirepass" => one(&|a| password.is_match(a)),
            "maxmemory" => one(&|a| memory.is_match(a)),
            "maxmemory-policy" => one(&|a| policies.contains(&a)),
            _ => false,
        };
        if !ok {
            return Err(at(n + 1, "directive not allowed"));
        }
    }
    Ok(())
}

/// Redis sockets Nextcloud may use: the manager's container sockets in a
/// project folder, the SynoCommunity package's socket, or a socket below a
/// volume. Never DSM's own (`/run/synocached.sock`) or other system sockets.
pub fn redis_socket_allowed(path: &str) -> bool {
    if path.contains("..") || path.contains("/@") || !path.ends_with(".sock") || path.chars().any(|c| c.is_control() || c == ' ') {
        return false;
    }
    path == super::redis::PACKAGE_SOCKET || (crate::validate::valid_volume_path(path) && path.len() <= 250)
}

/// A Web Station PHP profile name.
pub fn profile_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || " _.()-".contains(c))
}

/// A PHP ini directive name.
fn ini_name(k: &str) -> bool {
    !k.is_empty() && k.len() <= 80 && k.chars().all(|c| c.is_ascii_alphanumeric() || "._".contains(c))
}

/// Checks the parts of a Web Station call that end up in configuration.
pub fn web_station(call: &WebStation) -> Check {
    match call {
        WebStation::PhpProfile { profile, managed, .. } => {
            if managed.len() > 200 || !managed.iter().all(|k| ini_name(k)) {
                return refuse("managed keys");
            }
            php_profile(profile)
        }
        WebStation::OwnPhpProfile { service, from, name } => {
            if !super::nginx::valid_service_id(service) || !super::nginx::valid_service_id(from) || !profile_name(name) {
                return refuse("own profile");
            }
            Ok(())
        }
        WebStation::CreateService { display_name, .. } => {
            if display_name.is_empty() || display_name.len() > 128 || display_name.chars().any(char::is_control) {
                return refuse("display name");
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

// -------------------------------------------------------------------- PHP

#[derive(Debug, Clone, Copy)]
enum Kind {
    Int,
    Size,
    Bool,
    Word,
    Socket,
    SessionPath,
    Handler,
}

/// PHP settings the manager may write: what the generators emit plus a few
/// safe tunables. Everything that loads code or names files (prepend files,
/// extensions, include paths, preload, logs, mail programs) is missing on
/// purpose.
const PHP_KEYS: &[(&str, Kind)] = &[
    ("memory_limit", Kind::Size),
    ("upload_max_filesize", Kind::Size),
    ("post_max_size", Kind::Size),
    ("max_execution_time", Kind::Int),
    ("max_input_time", Kind::Int),
    ("max_input_vars", Kind::Int),
    ("max_file_uploads", Kind::Int),
    ("output_buffering", Kind::Word),
    ("default_socket_timeout", Kind::Int),
    ("date.timezone", Kind::Word),
    ("mysqli.default_socket", Kind::Socket),
    ("pdo_mysql.default_socket", Kind::Socket),
    ("session.save_handler", Kind::Handler),
    ("session.save_path", Kind::SessionPath),
    ("session.gc_maxlifetime", Kind::Int),
    ("redis.session.locking_enabled", Kind::Bool),
    ("redis.session.lock_retries", Kind::Int),
    ("redis.session.lock_wait_time", Kind::Int),
    ("opcache.enable", Kind::Bool),
    ("opcache.enable_cli", Kind::Bool),
    ("opcache.memory_consumption", Kind::Int),
    ("opcache.interned_strings_buffer", Kind::Int),
    ("opcache.max_accelerated_files", Kind::Int),
    ("opcache.max_wasted_percentage", Kind::Int),
    ("opcache.revalidate_freq", Kind::Int),
    ("opcache.validate_timestamps", Kind::Bool),
    ("opcache.save_comments", Kind::Bool),
    ("opcache.jit", Kind::Word),
    ("opcache.jit_buffer_size", Kind::Size),
    ("apc.enabled", Kind::Bool),
    ("apc.enable_cli", Kind::Bool),
    ("apc.shm_size", Kind::Size),
    ("apc.shm_segments", Kind::Int),
    ("apc.ttl", Kind::Int),
    ("apc.gc_ttl", Kind::Int),
    ("apc.entries_hint", Kind::Int),
    ("apc.slam_defense", Kind::Bool),
    ("realpath_cache_size", Kind::Size),
    ("realpath_cache_ttl", Kind::Int),
];

fn php_kind(key: &str) -> Option<Kind> {
    if let Some((_, kind)) = PHP_KEYS.iter().find(|(k, _)| *k == key) {
        return Some(*kind);
    }
    // FPM pool values (`pm.max_children`, `pm.process_idle_timeout`).
    let pool = key.strip_prefix("pm.")?;
    (!pool.is_empty() && pool.chars().all(|c| c.is_ascii_lowercase() || c == '_')).then_some(Kind::Word)
}

/// Whether a PHP setting may be set through the manager at all.
pub fn php_key_allowed(key: &str) -> bool {
    php_kind(key).is_some()
}

struct PhpPatterns {
    int: Regex,
    size: Regex,
    bool: Regex,
    word: Regex,
    socket: Regex,
    unix: Regex,
    tcp: Regex,
}

fn php_patterns() -> &'static PhpPatterns {
    static P: OnceLock<PhpPatterns> = OnceLock::new();
    P.get_or_init(|| PhpPatterns {
        int: re(r"^-?[0-9]{1,12}$"),
        size: re(r"^-?[0-9]{1,12}[KkMmGg]?$"),
        bool: re(r"^(?i:0|1|on|off|true|false|yes|no)$"),
        word: re(r"^[A-Za-z0-9_.+/-]{1,64}$"),
        socket: re(r"^/[A-Za-z0-9_./@ +-]{1,250}\.sock$"),
        unix: re(r"^unix://(/[A-Za-z0-9_./-]{1,250}\.sock)(\?[A-Za-z0-9=&_.~%-]{0,300})?$"),
        tcp: re(r"^tcp://([A-Za-z0-9.-]{1,253}|\[[0-9A-Fa-f:]{2,45}\]):[0-9]{1,5}(\?[A-Za-z0-9=&_.~%-]{0,300})?$"),
    })
}

/// Checks one PHP setting. The value may carry one pair of double quotes
/// (as the generators write it) and secret placeholders.
pub fn php_setting(key: &str, value: &str) -> Check {
    let Some(kind) = php_kind(key) else { return refuse(format!("php setting {key} not allowed")) };
    let v = neutral(value);
    let inner = v.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(&v);
    let bad = |what: &str| refuse(format!("php setting {key}: {what}"));
    if inner.chars().any(|c| c.is_control() || "\"'$`{}\\;|^~!()[]".contains(c)) {
        return bad("character");
    }
    if inner.contains("..") || inner.to_ascii_lowercase().ends_with(".so") {
        return bad("value");
    }
    let p = php_patterns();
    let ok = match kind {
        Kind::Int => p.int.is_match(inner),
        Kind::Size => p.size.is_match(inner),
        Kind::Bool => p.bool.is_match(inner),
        // Empty means "off" or "default" (Web Station writes `output_buffering =`).
        Kind::Word => inner.is_empty() || p.word.is_match(inner),
        Kind::Socket => p.socket.is_match(inner),
        Kind::Handler => inner == "files" || inner == "redis",
        Kind::SessionPath => {
            // Placeholders are judged in the original text (neutral() hides them).
            let raw = value.trim();
            let raw = raw.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(raw);
            if let Some(c) = p.unix.captures(inner) {
                redis_socket_allowed(&c[1]) && session_query_ok(raw)
            } else if let Some(c) = p.tcp.captures(inner) {
                let host = c[1].trim_start_matches('[').trim_end_matches(']');
                crate::validate::valid_redis_host(host) && session_query_ok(raw)
            } else {
                inner.is_empty() || ((valid_volume_path(inner) || is_inside(inner, "/tmp")) && !inner.contains(' '))
            }
        }
    };
    if ok { Ok(()) } else { bad("value") }
}

/// The query of a Redis `session.save_path`: only the parameters the
/// manager writes, each once, with a plain value or a secret placeholder.
fn session_query_ok(path: &str) -> bool {
    let Some((_, query)) = path.split_once('?') else { return true };
    let mut seen: Vec<&str> = Vec::new();
    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else { return false };
        if seen.contains(&k) {
            return false;
        }
        seen.push(k);
        let ok = match k {
            "persistent" => v == "0" || v == "1",
            // Spreads sessions over several servers; kept as the user wrote it.
            "weight" => (1..=3).contains(&v.len()) && v.chars().all(|c| c.is_ascii_digit()),
            "database" => v.len() <= 2 && v.chars().all(|c| c.is_ascii_digit()),
            "timeout" | "read_timeout" => v.len() <= 8 && v.chars().all(|c| c.is_ascii_digit() || c == '.'),
            "auth" => {
                v.strip_prefix(super::SECRET_PREFIX)
                    .and_then(|x| x.strip_suffix(super::SECRET_SUFFIX))
                    .is_some_and(|name| [super::secret::REDIS, super::secret::REDIS_EXTERNAL].contains(&name))
                    || v.chars().all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c))
            }
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// The manager's CLI ini: comments, the two extensions it loads, and
/// allowed settings in `key = value` form.
pub fn php_cli_ini(text: &str) -> Check {
    let line_re = re(r"^([A-Za-z0-9_.-]{1,64}) ?= ?(.*)$");
    for (n, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with(';') {
            continue;
        }
        if l == "extension = apcu.so" || l == "extension = redis.so" {
            continue;
        }
        let caps = line_re.captures(l).ok_or_else(|| at(n + 1, "not a setting"))?;
        php_setting(&caps[1], caps[2].trim()).map_err(|e| at(n + 1, &e.0))?;
    }
    Ok(())
}

/// A part of `open_basedir`: absolute, no tricks, and not a system folder
/// (or a parent of one).
pub fn open_basedir_part(part: &str) -> bool {
    if !part.starts_with('/') || part.contains("..") || part.contains(':') || part.len() > 255 || part.chars().any(char::is_control) {
        return false;
    }
    let p = part.trim_end_matches('/');
    if p.is_empty() || p.contains("//") {
        return false;
    }
    if ["/dev/urandom", "/proc/meminfo", "/proc/cpuinfo", "/proc/uptime", "/run/mysqld", "/run/redis", "/var/packages/redis/var"]
        .contains(&p)
    {
        return true;
    }
    if let Some(name) = p.strip_prefix("/sys/class/net/") {
        return !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
    }
    const SYSTEM: &[&str] = &[
        "/etc",
        "/etc.defaults",
        "/root",
        "/proc",
        "/sys",
        "/dev",
        "/run",
        "/var/run",
        "/boot",
        "/var/log",
        "/var/lib",
        "/var/packages",
        "/usr/syno/etc",
        "/usr/local/etc",
        "/lib",
        "/usr/lib",
        "/usr/local/lib",
    ];
    if SYSTEM.iter().any(|s| is_inside(p, s) || is_inside(s, p)) {
        return false;
    }
    if let Some(rest) = p.strip_prefix("/volume") {
        let mut parts = rest.split('/');
        let digits = parts.next().unwrap_or_default();
        let below: Vec<&str> = parts.collect();
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) || below.is_empty() {
            return false;
        }
        if below.iter().any(|c| c.starts_with("@app") || c.starts_with("@docker") || c.starts_with("@sharesnap")) {
            return false;
        }
    }
    true
}

/// Parameters of a Web Station PHP profile.
pub fn php_profile(profile: &Value) -> Check {
    let Some(map) = profile.as_object() else { return refuse("profile is no object") };
    fn text(v: &Value, max: usize) -> Option<&str> {
        v.as_str().filter(|s| s.len() <= max && !s.chars().any(char::is_control))
    }
    for (key, value) in map {
        let ok = match key.as_str() {
            "profile_name" => value.as_str().is_some_and(profile_name),
            "profile_desc" => text(value, 200).is_some(),
            "uuid" => value.as_str().is_some_and(super::nginx::valid_service_id),
            "backend" => value.as_u64().is_some_and(|b| b < 1000),
            "enable_cache" | "display_errors" | "custom_open_basedir" => value.is_boolean(),
            "enable_xdebug" => value == &Value::Bool(false),
            "open_basedir" => value.as_str().is_some_and(|s| s.split(':').all(open_basedir_part)),
            "fpm_settings" => fpm_settings(value),
            "extensions" => value.as_array().is_some_and(|list| {
                list.iter().all(|e| {
                    e.as_str().is_some_and(|s| {
                        !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ' ')
                    })
                })
            }),
            "php_settings" => match value.as_object() {
                Some(settings) => {
                    for (k, v) in settings {
                        let Some(v) = v.as_str() else { return refuse(format!("php setting {k}: value")) };
                        php_setting(k, v)?;
                    }
                    true
                }
                None => false,
            },
            _ => return refuse(format!("profile field {key} not allowed")),
        };
        if !ok {
            return refuse(format!("profile field {key}"));
        }
    }
    Ok(())
}

fn fpm_settings(value: &Value) -> bool {
    value.as_object().is_some_and(|m| {
        m.iter().all(|(k, v)| match k.as_str() {
            "mode" => v.as_str().is_some_and(|s| ["static", "dynamic", "ondemand"].contains(&s)),
            "max_children" | "start_servers" | "min_spare_servers" | "max_spare_servers" => v.as_u64().is_some_and(|n| n <= 10_000),
            _ => false,
        })
    })
}

// ----------------------------------------------------------------- Apache

/// The manager's block in Apache's `user.conf`: exactly the directives the
/// generator writes, with their argument forms.
pub fn apache_block(text: &str) -> Check {
    static P: OnceLock<Vec<Regex>> = OnceLock::new();
    let lines = P.get_or_init(|| {
        [
            r"^ServerName [A-Za-z0-9.-]{1,253}$",
            r"^(ServerLimit|MaxRequestWorkers|TimeOut) [0-9]{1,6}$",
            r"^RequestReadTimeout( (header|body|handshake)=[0-9]{1,5}(-[0-9]{1,5})?(,MinRate=[0-9]{1,9})?)+$",
            r#"^RedirectMatch 30[1278] "[A-Za-z0-9^$.\\/()?_-]{1,200}" "/[A-Za-z0-9./_-]{0,200}"$"#,
        ]
        .iter()
        .map(|p| re(p))
        .collect()
    });
    let if_module = re(r"^<IfModule (mpm_worker_module|mpm_event_module|reqtimeout_module)>$");
    let if_root = re(r#"^<If "%\{DOCUMENT_ROOT\} == '([^'"\\]+)'">$"#);
    let mut open: Vec<&str> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.ends_with('\\') {
            return Err(at(n + 1, "line continuation"));
        }
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if if_module.is_match(l) {
            open.push("IfModule");
        } else if let Some(c) = if_root.captures(l) {
            if !valid_volume_path(&c[1]) {
                return Err(at(n + 1, "document root"));
            }
            open.push("If");
        } else if l == "</IfModule>" || l == "</If>" {
            let want = if l == "</If>" { "If" } else { "IfModule" };
            if open.pop() != Some(want) {
                return Err(at(n + 1, "unbalanced section"));
            }
        } else if !lines.iter().any(|r| r.is_match(l)) {
            let word = l.split_whitespace().next().unwrap_or_default();
            return Err(at(n + 1, &format!("directive {} not allowed", word.trim_start_matches('<'))));
        }
        if open.len() > 2 {
            return Err(at(n + 1, "nesting"));
        }
    }
    if open.is_empty() { Ok(()) } else { refuse("unclosed section") }
}

// ------------------------------------------------------------------ nginx

/// The include file of a Web Station nginx service.
pub fn nginx_user_conf(text: &str) -> Check {
    match super::nginx::unsafe_directives(text).into_iter().next() {
        Some(problem) => Err(Unsafe(problem)),
        None => Ok(()),
    }
}

// ----------------------------------------------------------------- sysctl

/// The manager's block in `/etc/sysctl.conf`: known keys, numbers only.
/// DSM applies the whole file at boot, so the file is checked, not only
/// the values applied at once.
pub fn sysctl_block(text: &str) -> Check {
    let line_re = re(r"^([a-z0-9_.]{1,64})\s*=\s*([0-9][0-9 ]{0,63})$");
    for (n, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let caps = line_re.captures(l).ok_or_else(|| at(n + 1, "not a key = number line"))?;
        if !sysctl::ALLOWED.contains(&&caps[1]) {
            return Err(at(n + 1, &format!("key {} not allowed", &caps[1])));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- MariaDB

const MARIADB_SERVER_KEYS: &[&str] = &[
    "character_set_server",
    "collation_server",
    "transaction_isolation",
    "innodb_buffer_pool_size",
    "innodb_log_file_size",
    "innodb_log_buffer_size",
    "innodb_file_per_table",
    "max_connections",
    "max_allowed_packet",
    "tmp_table_size",
    "max_heap_table_size",
    "log_bin",
    "binlog_format",
    "binlog_expire_logs_seconds",
    "skip_log_bin",
    "slow_query_log",
    "long_query_time",
    "log_queries_not_using_indexes",
    "default_time_zone",
    "socket",
    "skip_networking",
];

/// MariaDB option files: server sections with the generator's keys and a
/// `[client]` section with character set and socket.
pub fn mariadb_cnf(text: &str) -> Check {
    let section_re = re(r"^\[([A-Za-z0-9_-]{1,32})\]$");
    let line_re = re(r"^([A-Za-z0-9_-]{1,64})\s*=\s*(.*)$");
    let word = re(r"^[A-Za-z0-9_-]{1,64}$");
    let number = re(r"^[0-9]{1,15}[KkMmGg]?$");
    let socket = re(r"^/run/mysqld/[A-Za-z0-9_.-]{1,64}\.sock$");
    let tz = re(r"^'[A-Za-z0-9_+/:-]{1,64}'$");
    let mut section: Option<String> = None;
    for (n, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        if let Some(c) = section_re.captures(l) {
            let name = c[1].to_ascii_lowercase();
            if !["mysqld", "mariadbd", "server", "client"].contains(&name.as_str()) {
                return Err(at(n + 1, &format!("section {name} not allowed")));
            }
            section = Some(name);
            continue;
        }
        let Some(section) = &section else { return Err(at(n + 1, "setting outside a section")) };
        let caps = line_re.captures(l).ok_or_else(|| at(n + 1, "not a key = value line"))?;
        let key = caps[1].to_ascii_lowercase().replace('-', "_");
        let value = caps[2].trim();
        let ok = match (section.as_str(), key.as_str()) {
            ("client", "default_character_set") => word.is_match(value),
            (_, "socket") => socket.is_match(value),
            ("client", _) => false,
            (_, "default_time_zone") => tz.is_match(value) || value == "SYSTEM",
            (_, "log_bin") => word.is_match(value),
            (_, k) if MARIADB_SERVER_KEYS.contains(&k) => word.is_match(value) || number.is_match(value),
            _ => false,
        };
        if !ok {
            return Err(at(n + 1, &format!("{section}.{key} not allowed")));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ Redis

/// `redis.conf` of the manager's container.
pub fn redis_conf(text: &str) -> Check {
    let digits = re(r"^[0-9]{1,9}$");
    let password = re(r"^[A-Za-z0-9._~+-]{1,256}$");
    let memory = re(r"^[0-9]{1,15}([KkMmGg][Bb]?)?$");
    let bind = re(r"^-?[0-9A-Fa-f:.*]{1,45}$");
    let policies =
        ["noeviction", "allkeys-lru", "volatile-lru", "allkeys-lfu", "volatile-lfu", "allkeys-random", "volatile-random", "volatile-ttl"];
    for (n, line) in neutral(text).lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let words: Vec<&str> = l.split_whitespace().collect();
        let name = words[0].to_ascii_lowercase();
        let args = &words[1..];
        let one = |f: &dyn Fn(&str) -> bool| args.len() == 1 && f(args[0]);
        let ok = match name.as_str() {
            "port" | "tcp-backlog" | "databases" | "timeout" | "tcp-keepalive" => one(&|a| digits.is_match(a)),
            "unixsocket" => one(&|a| a.strip_prefix("/run/redis/").is_some_and(|f| re(r"^[A-Za-z0-9_.-]{1,64}\.sock$").is_match(f))),
            "unixsocketperm" => one(&|a| a.len() <= 4 && a.chars().all(|c| ('0'..='7').contains(&c))),
            "bind" => !args.is_empty() && args.len() <= 4 && args.iter().all(|a| bind.is_match(a)),
            "protected-mode" | "appendonly" => one(&|a| a == "yes" || a == "no"),
            "requirepass" => one(&|a| password.is_match(a)),
            "maxmemory" => one(&|a| memory.is_match(a)),
            "maxmemory-policy" => one(&|a| policies.contains(&a)),
            "save" => args == [r#""""#] || (!args.is_empty() && args.iter().all(|a| digits.is_match(a))),
            _ => false,
        };
        if !ok {
            return Err(at(n + 1, &format!("directive {name} not allowed")));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- Compose

/// Keys of `.env` in a project folder. Compose reads the file for its own
/// settings too (`COMPOSE_FILE`, `DOCKER_HOST`), so only these may appear.
const ENV_KEYS: &[&str] = &[
    "MARIADB_ROOT_PASSWORD",
    "MARIADB_PASSWORD",
    "MYSQL_PASSWORD",
    "REDIS_PASSWORD",
    "REDIS_HOST_PASSWORD",
    "NEXTCLOUD_ADMIN_USER",
    "NEXTCLOUD_ADMIN_PASSWORD",
];

/// `.env` of a project.
pub fn compose_env(text: &str) -> Check {
    let line_re = re(r"^([A-Z_][A-Z0-9_]{0,63})=([A-Za-z0-9._@+-]{0,256})$");
    for (n, line) in neutral(text).lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let caps = line_re.captures(l).ok_or_else(|| at(n + 1, "not a KEY=value line"))?;
        if !ENV_KEYS.contains(&&caps[1]) {
            return Err(at(n + 1, &format!("variable {} not allowed", &caps[1])));
        }
    }
    Ok(())
}

/// A YAML node without anchors, aliases or tags.
#[derive(Debug, Clone, PartialEq)]
enum Node {
    Scalar(String),
    Seq(Vec<Node>),
    Map(Vec<(String, Node)>),
}

fn yaml_tree(text: &str) -> Result<Node, Unsafe> {
    use yaml_rust2::parser::{Event, Parser};

    fn next(p: &mut Parser<std::str::Chars<'_>>) -> Result<Event, Unsafe> {
        p.next_token().map(|(e, _)| e).map_err(|e| Unsafe(format!("yaml: {e}")))
    }

    fn node(p: &mut Parser<std::str::Chars<'_>>, ev: Event, depth: usize) -> Result<Node, Unsafe> {
        if depth > 12 {
            return refuse("yaml: nesting");
        }
        match ev {
            Event::Scalar(v, _, 0, None) => Ok(Node::Scalar(v)),
            Event::SequenceStart(0, None) => {
                let mut items = Vec::new();
                loop {
                    let ev = next(p)?;
                    if ev == Event::SequenceEnd {
                        return Ok(Node::Seq(items));
                    }
                    items.push(node(p, ev, depth + 1)?);
                }
            }
            Event::MappingStart(0, None) => {
                let mut entries: Vec<(String, Node)> = Vec::new();
                loop {
                    let key = match next(p)? {
                        Event::MappingEnd => return Ok(Node::Map(entries)),
                        Event::Scalar(k, _, 0, None) => k,
                        _ => return refuse("yaml: complex key"),
                    };
                    if entries.iter().any(|(k, _)| *k == key) {
                        return refuse(format!("yaml: duplicate key {key}"));
                    }
                    let ev = next(p)?;
                    entries.push((key, node(p, ev, depth + 1)?));
                }
            }
            Event::Alias(_) => refuse("yaml: alias"),
            _ => refuse("yaml: anchor or tag"),
        }
    }

    let mut p = Parser::new_from_str(text);
    if next(&mut p)? != Event::StreamStart || next(&mut p)? != Event::DocumentStart {
        return refuse("yaml: no document");
    }
    let ev = next(&mut p)?;
    let root = node(&mut p, ev, 0)?;
    if next(&mut p)? != Event::DocumentEnd || next(&mut p)? != Event::StreamEnd {
        return refuse("yaml: more than one document");
    }
    Ok(root)
}

impl Node {
    fn scalar(&self) -> Option<&str> {
        match self {
            Self::Scalar(s) => Some(s),
            _ => None,
        }
    }

    fn all_scalars(&self, f: &mut dyn FnMut(&str) -> Check) -> Check {
        match self {
            Self::Scalar(s) => f(s),
            Self::Seq(items) => items.iter().try_for_each(|i| i.all_scalars(f)),
            Self::Map(entries) => entries.iter().try_for_each(|(k, v)| {
                f(k)?;
                v.all_scalars(f)
            }),
        }
    }
}

fn map_of<'a>(node: &'a Node, what: &str, allowed: &[&str]) -> Result<&'a [(String, Node)], Unsafe> {
    let Node::Map(entries) = node else { return refuse(format!("{what}: no mapping")) };
    if let Some((k, _)) = entries.iter().find(|(k, _)| !allowed.contains(&k.as_str())) {
        return refuse(format!("{what}: key {k} not allowed"));
    }
    Ok(entries)
}

fn scalar_matches(node: &Node, what: &str, pattern: &Regex) -> Check {
    if node.scalar().is_some_and(|s| pattern.is_match(s)) { Ok(()) } else { refuse(format!("{what}: value")) }
}

fn seq_of_scalars(node: &Node, what: &str, check: &dyn Fn(&str) -> bool) -> Check {
    let Node::Seq(items) = node else { return refuse(format!("{what}: no list")) };
    if items.iter().all(|i| i.scalar().is_some_and(check)) { Ok(()) } else { refuse(format!("{what}: value")) }
}

/// A bind mount `source:target[:ro|rw]`: sources only below a volume (no
/// system folder like `@docker`) or the project's own `./conf`.
fn bind_mount(spec: &str) -> bool {
    let parts: Vec<&str> = spec.split(':').collect();
    let (source, target) = match parts.as_slice() {
        [s, t] | [s, t, "ro" | "rw"] => (*s, *t),
        _ => return false,
    };
    let target_ok =
        target.starts_with('/') && !target.contains("..") && target.chars().all(|c| c.is_ascii_alphanumeric() || "._/@-".contains(c));
    let source_ok = if let Some(rest) = source.strip_prefix("./conf/") {
        !rest.is_empty() && !rest.contains("..") && rest.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    } else {
        valid_volume_path(source) && !source.contains("..") && !source.split('/').any(|c| c.starts_with('@'))
    };
    target_ok && source_ok
}

const SERVICE_KEYS: &[&str] = &[
    "image",
    "container_name",
    "restart",
    "labels",
    "env_file",
    "environment",
    "volumes",
    "network_mode",
    "networks",
    "healthcheck",
    "command",
    "ports",
    "depends_on",
    "sysctls",
];

/// A compose file of the manager: the generator's services and keys only.
pub fn compose_yaml(text: &str) -> Check {
    let root = yaml_tree(&neutral(text))?;
    // No interpolation from the environment or `.env` (`$$` is a literal `$`).
    root.all_scalars(&mut |s| {
        if s.replace("$$", "").contains('$') { refuse("variable interpolation") } else { Ok(()) }
    })?;
    let name_re = re(r"^[a-z0-9][a-z0-9_.-]{0,63}$");
    let top = map_of(&root, "file", &["name", "services", "networks"])?;
    let mut has_services = false;
    for (key, value) in top {
        match key.as_str() {
            "name" => scalar_matches(value, "name", &name_re)?,
            "services" => {
                has_services = true;
                if value.scalar().is_some_and(|s| ["", "~", "null"].contains(&s)) {
                    // No container needed (packages for database and cache).
                    continue;
                }
                let Node::Map(services) = value else { return refuse("services: no mapping") };
                for (name, service) in services {
                    if !name_re.is_match(name) {
                        return refuse("service name");
                    }
                    compose_service(name, service)?;
                }
            }
            _ => compose_networks(value)?,
        }
    }
    if has_services { Ok(()) } else { refuse("no services") }
}

fn compose_service(name: &str, service: &Node) -> Check {
    let image_re = re(r"^[a-z0-9][a-z0-9._/:@-]{0,200}$");
    let container_re = re(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,127}$");
    let env_key = re(r"^[A-Za-z_][A-Za-z0-9_]{0,63}$");
    let net_re = re(r"^[a-z0-9][a-z0-9_-]{0,63}$");
    let port_re = re(r"^127\.0\.0\.1:[0-9]{1,5}:[0-9]{1,5}(/tcp)?$");
    let digits = re(r"^[0-9]{1,9}$");
    let duration = re(r"^[0-9]{1,6}(ms|s|m|h)$");
    let w = |what: &str| format!("{name}.{what}");
    for (key, value) in map_of(service, name, SERVICE_KEYS)? {
        match key.as_str() {
            "image" => scalar_matches(value, &w("image"), &image_re)?,
            "container_name" => scalar_matches(value, &w("container_name"), &container_re)?,
            "restart" => {
                if !value.scalar().is_some_and(|s| ["no", "always", "unless-stopped", "on-failure"].contains(&s)) {
                    return refuse(w("restart"));
                }
            }
            "labels" => {
                let Node::Map(labels) = value else { return refuse(w("labels")) };
                if labels.iter().any(|(_, v)| v.scalar().is_none()) {
                    return refuse(w("labels"));
                }
            }
            "env_file" => {
                let ok = value.scalar() == Some(".env") || seq_of_scalars(value, "env_file", &|s| s == ".env").is_ok();
                if !ok {
                    return refuse(w("env_file"));
                }
            }
            "environment" => {
                let Node::Map(vars) = value else { return refuse(w("environment")) };
                if vars.iter().any(|(k, v)| !env_key.is_match(k) || v.scalar().is_none()) {
                    return refuse(w("environment"));
                }
            }
            "volumes" => seq_of_scalars(value, &w("volumes"), &bind_mount)?,
            "network_mode" => {
                if value.scalar() != Some("none") {
                    return refuse(w("network_mode"));
                }
            }
            "networks" => seq_of_scalars(value, &w("networks"), &|s| net_re.is_match(s))?,
            "healthcheck" => {
                for (k, v) in map_of(value, &w("healthcheck"), &["test", "interval", "timeout", "retries", "start_period"])? {
                    let ok = match k.as_str() {
                        "test" => v.scalar().is_some() || seq_of_scalars(v, "test", &|_| true).is_ok(),
                        "retries" => v.scalar().is_some_and(|s| digits.is_match(s)),
                        _ => v.scalar().is_some_and(|s| duration.is_match(s)),
                    };
                    if !ok {
                        return refuse(w("healthcheck"));
                    }
                }
            }
            "command" => {
                if value.scalar().is_none() && seq_of_scalars(value, "command", &|_| true).is_err() {
                    return refuse(w("command"));
                }
            }
            "ports" => seq_of_scalars(value, &w("ports"), &|s| port_re.is_match(s))?,
            "depends_on" => {
                let Node::Map(deps) = value else { return refuse(w("depends_on")) };
                for (dep, v) in deps {
                    let entries = map_of(v, &w("depends_on"), &["condition"])?;
                    let ok = net_re.is_match(dep)
                        && entries.iter().all(|(_, c)| {
                            c.scalar()
                                .is_some_and(|s| ["service_healthy", "service_started", "service_completed_successfully"].contains(&s))
                        });
                    if !ok {
                        return refuse(w("depends_on"));
                    }
                }
            }
            // Namespaced to the container; only the listen backlog.
            _ => {
                for (k, v) in map_of(value, &w("sysctls"), &["net.core.somaxconn"])? {
                    if !v.scalar().is_some_and(|s| digits.is_match(s)) {
                        return refuse(format!("{}: {k}", w("sysctls")));
                    }
                }
            }
        }
    }
    Ok(())
}

fn compose_networks(value: &Node) -> Check {
    let Node::Map(networks) = value else { return refuse("networks: no mapping") };
    let address = re(r"^[0-9A-Fa-f:./]{1,49}$");
    for (name, network) in networks {
        if !re(r"^[a-z0-9][a-z0-9_-]{0,63}$").is_match(name) {
            return refuse("network name");
        }
        for (_, ipam) in map_of(network, "network", &["ipam"])? {
            for (_, config) in map_of(ipam, "ipam", &["config"])? {
                let Node::Seq(entries) = config else { return refuse("ipam.config: no list") };
                for entry in entries {
                    for (_, v) in map_of(entry, "ipam.config", &["subnet", "gateway"])? {
                        scalar_matches(v, "ipam.config", &address)?;
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{apache, compose, cron, mariadb, nginx, php, redis};
    use crate::templates;
    use ncm_api::{CacheKind, DatabaseKind, Profile, RuntimeKind, SystemFacts, TemplateId};

    fn facts() -> SystemFacts {
        SystemFacts {
            memory_mb: 8192,
            cpu_cores: 4,
            interfaces: vec!["ovs_eth0".into()],
            timezone: "Europe/Berlin".into(),
            ..SystemFacts::default()
        }
    }

    fn profiles() -> Vec<Profile> {
        let mut out = Vec::new();
        for id in [TemplateId::Recommended, TemplateId::Lean, TemplateId::ManyUsers] {
            let mut p = templates::build(id, &facts());
            p.hostname = "cloud.example.com".into();
            out.push(p.clone());
            let mut docker = p.clone();
            docker.runtime.kind = RuntimeKind::Docker;
            out.push(docker);
            let mut package = p.clone();
            package.database.kind = DatabaseKind::Mariadb10Package;
            package.cache.kind = CacheKind::RedisPackage;
            package.database.binlog = true;
            package.database.slow_log = true;
            package.cache.tcp_backlog = 4096;
            out.push(package);
        }
        out
    }

    #[test]
    fn generator_output_passes() {
        for p in profiles() {
            let project = ManagedFile::Compose { project: p.paths.project.clone() };
            managed_file(&ManagedFile::PhpCliIni { php: "8.4".into() }, &php::cli_ini(&p)).unwrap();
            let ws = php::web_station_profile(&p, &facts(), Some("123e4567-e89b-42d3-a456-426614174000"), 13);
            php_profile(&ws).unwrap_or_else(|e| panic!("{e}: {ws}"));
            managed_file(&project, &compose::native_services(&p)).unwrap();
            managed_file(&project, &compose::docker_services(&p, 18080)).unwrap_or_else(|e| panic!("{e}"));
            let mut env = compose::env_file(&p);
            env.push_str("NEXTCLOUD_ADMIN_USER=admin\nNEXTCLOUD_ADMIN_PASSWORD=@@NCM_SECRET:nc_admin_initial@@\n");
            managed_file(&ManagedFile::ComposeEnv { project: p.paths.project.clone() }, &env).unwrap();
            managed_file(
                &ManagedFile::MariadbCnf { project: p.paths.project.clone() },
                &mariadb::server_cnf(&p, Some("/run/mysqld/mysqld.sock")),
            )
            .unwrap();
            managed_file(&ManagedFile::RedisConf { project: p.paths.project.clone() }, &redis::redis_conf(&p, Some("/run/redis"))).unwrap();
            managed_file(&ManagedFile::RedisConf { project: p.paths.project.clone() }, &redis::redis_conf(&p, None)).unwrap();
            let socket = "/run/php-fpm/php-123e4567-e89b-42d3-a456-426614174000.sock";
            managed_file(&ManagedFile::NginxUserConf { service: "x".into() }, &nginx::native_user_conf(&p, socket)).unwrap();
            block_file(BlockFile::ApacheUserConf, &apache::user_conf_block(&p)).unwrap();
            let mut kernel = std::collections::BTreeMap::new();
            kernel.insert("vm.overcommit_memory".to_string(), "1".to_string());
            kernel.insert("net.core.somaxconn".to_string(), "65535".to_string());
            block_file(BlockFile::Sysctl, &sysctl::block(&kernel)).unwrap();
            // The MariaDB 10 block as the plan builds it.
            let cnf = mariadb::server_cnf(&p, None).replace("[mysqld]\n", "").replace("[client]\n", "");
            let body: String =
                cnf.lines().filter(|l| !l.starts_with('#') && !l.starts_with("default_character_set")).map(|l| format!("{l}\n")).collect();
            block_file(BlockFile::Mariadb10Cnf, &format!("[mysqld]\n{body}")).unwrap();
            let _ = cron::command(&p, "");
        }
    }

    #[test]
    fn filled_secrets_pass() {
        let p = Profile::default();
        let filled = super::super::fill_secrets(&redis::redis_conf(&p, Some("/run/redis")), |_| Some("Abc123xyz".into())).unwrap();
        redis_conf(&filled).unwrap();
        let env = super::super::fill_secrets(&compose::env_file(&p), |_| Some("Abc123xyz".into())).unwrap();
        compose_env(&env).unwrap();
    }

    #[test]
    fn php_attacks_are_refused() {
        for (k, v) in [
            ("auto_prepend_file", "data://text/plain;base64,PD9waHAgc3lzdGVtKCdpZCcpOw=="),
            ("auto_append_file", "/tmp/x.php"),
            ("allow_url_include", "1"),
            ("allow_url_fopen", "1"),
            ("include_path", "/tmp"),
            ("extension", "/tmp/evil.so"),
            ("zend_extension", "/tmp/evil.so"),
            ("extension_dir", "/tmp"),
            ("opcache.preload", "/tmp/x.php"),
            ("opcache.preload_user", "root"),
            ("opcache.file_cache", "/tmp"),
            ("open_basedir", "/"),
            ("disable_functions", ""),
            ("sendmail_path", "/tmp/x"),
            ("mail.log", "/etc/cron.d/x"),
            ("error_log", "/etc/cron.d/x"),
            ("user_ini.filename", ".user.ini"),
            ("cgi.fix_pathinfo", "1"),
            ("apc.preload_path", "/tmp"),
            ("session.save_handler", "user"),
            ("memory_limit", "1G\nauto_prepend_file=/tmp/x"),
            ("memory_limit", "${HOME}"),
            ("date.timezone", "evil.so"),
            ("session.save_path", "/etc/cron.d"),
            ("session.save_path", "/volume1/../etc"),
            ("mysqli.default_socket", "/tmp/x\"; auto_prepend_file=\"/tmp/x"),
        ] {
            assert!(php_setting(k, v).is_err(), "{k} = {v}");
        }
        assert!(php_setting("memory_limit", "1G").is_ok());
        assert!(php_setting("pm.max_children", "20").is_ok());
        assert!(
            php_setting(
                "session.save_path",
                "\"unix:///volume1/docker/nc/sockets/redis/redis.sock?persistent=1&database=10&auth=@@NCM_SECRET:redis_password@@\""
            )
            .is_ok()
        );
        for ini in [
            "auto_prepend_file = \"data://text/plain;base64,PD9waHA=\"\n",
            "memory_limit = 1G\n[PATH=/tmp]\nmemory_limit = 2G\n",
            "extension = /tmp/evil.so\n",
            "zend_extension = xdebug.so\n",
            "memory_limit = 1G ; comment\n",
        ] {
            assert!(php_cli_ini(ini).is_err(), "{ini}");
        }
    }

    #[test]
    fn profile_attacks_are_refused() {
        let p = templates::build(TemplateId::Recommended, &facts());
        let good = php::web_station_profile(&p, &facts(), None, 13);
        let mut bad = good.clone();
        bad["php_settings"]["auto_prepend_file"] = "data://x".into();
        assert!(php_profile(&bad).is_err());
        let mut bad = good.clone();
        bad["open_basedir"] = "/".into();
        assert!(php_profile(&bad).is_err());
        let mut bad = good.clone();
        bad["open_basedir"] = "/volume1/web:/etc".into();
        assert!(php_profile(&bad).is_err());
        let mut bad = good.clone();
        bad["enable_xdebug"] = true.into();
        assert!(php_profile(&bad).is_err());
        let mut bad = good.clone();
        bad["extensions"] = serde_json::json!(["../../tmp/evil"]);
        assert!(php_profile(&bad).is_err());
        let mut bad = good;
        bad["user"] = "root".into();
        assert!(php_profile(&bad).is_err());
    }

    #[test]
    fn open_basedir_parts() {
        for ok in ["/volume1/web/nextcloud", "/tmp", "/var/services/tmp", "/dev/urandom", "/sys/class/net/ovs_eth0", "/run/mysqld"] {
            assert!(open_basedir_part(ok), "{ok}");
        }
        for bad in
            ["/", "/etc", "/etc/", "/usr", "/var", "/proc/self", "/sys", "/volume1", "/volume1/@appconf", "/root", "relative", "/a/../etc"]
        {
            assert!(!open_basedir_part(bad), "{bad}");
        }
    }

    #[test]
    fn apache_attacks_are_refused() {
        for block in [
            "LoadModule evil_module /tmp/evil.so\n",
            "Include /etc/shadow\n",
            "IncludeOptional /tmp/*.conf\n",
            "ErrorLog \"|/bin/sh -c id\"\n",
            "CustomLog \"|/tmp/x\" common\n",
            "TransferLog /tmp/x\n",
            "SetEnv LD_PRELOAD /tmp/x.so\n",
            "Define x\n",
            "Alias /x /etc\n",
            "ScriptAlias /cgi /tmp\n",
            "Action x /tmp/x\n",
            "AddHandler cgi-script .txt\n",
            "ServerName localhost \\\nInclude /etc/shadow\n",
            "<IfModule mpm_worker_module>\nServerLimit 4\n",
            "</IfModule>\n",
            "<Directory />\nRequire all granted\n</Directory>\n",
            "<If \"%{DOCUMENT_ROOT} == '/etc'\">\n</If>\n",
            "RedirectMatch 301 \"^/x$\" \"http://evil.example\"\n",
        ] {
            assert!(apache_block(block).is_err(), "{block}");
        }
    }

    #[test]
    fn sysctl_attacks_are_refused() {
        for block in [
            "kernel.core_pattern = |/tmp/x\n",
            "kernel.modprobe = /tmp/x\n",
            "vm.overcommit_memory = 1; x\n",
            "vm.overcommit_memory = abc\n",
            "vm.overcommit_memory = 1\n# END Manager for Nextcloud\nkernel.core_pattern=|/tmp/x\n",
        ] {
            assert!(block_file(BlockFile::Sysctl, block).is_err(), "{block}");
        }
    }

    #[test]
    fn mariadb_attacks_are_refused() {
        for cnf in [
            "[mysqld_safe]\nmalloc-lib = /tmp/x.so\n",
            "[mysqld]\nplugin-load-add = evil.so\n",
            "[mysqld]\nplugin_load = x\n",
            "[mysqld]\ninit-file = /tmp/x.sql\n",
            "[mysqld]\ninit_connect = 'DROP DATABASE x'\n",
            "[mysqld]\nsecure_file_priv = /\n",
            "[mysqld]\ngeneral_log_file = /etc/cron.d/x\n",
            "[mysqld]\nslow_query_log_file = /etc/x\n",
            "[mysqld]\nlog_bin = /etc/x\n",
            "[mysqld]\nsocket = /etc/x.sock\n",
            "!include /etc/shadow\n",
            "max_connections = 10\n",
            "[client]\npassword = x\n",
        ] {
            assert!(mariadb_cnf(cnf).is_err(), "{cnf}");
        }
    }

    #[test]
    fn redis_attacks_are_refused() {
        for conf in [
            "loadmodule /tmp/x.so\n",
            "rename-command CONFIG \"\"\n",
            "dir /etc\n",
            "dbfilename shadow\n",
            "include /etc/x\n",
            "unixsocket /etc/x.sock\n",
            "requirepass \"a b\"\n",
            "logfile /etc/x\n",
        ] {
            assert!(redis_conf(conf).is_err(), "{conf}");
        }
    }

    #[test]
    fn env_attacks_are_refused() {
        for env in ["COMPOSE_FILE=/tmp/x.yaml\n", "DOCKER_HOST=tcp://evil\n", "REDIS_PASSWORD=$(id)\n", "REDIS_PASSWORD=\"x\"\n"] {
            assert!(compose_env(env).is_err(), "{env}");
        }
    }

    #[test]
    fn compose_attacks_are_refused() {
        let base = |service: &str| format!("name: nc\nservices:\n  db:\n    image: \"mariadb:11.8\"\n{service}");
        for extra in [
            "    privileged: true\n",
            "    cap_add: [SYS_ADMIN]\n",
            "    devices: [\"/dev/sda:/dev/sda\"]\n",
            "    security_opt: [\"apparmor:unconfined\"]\n",
            "    pid: host\n",
            "    ipc: host\n",
            "    network_mode: host\n",
            "    userns_mode: host\n",
            "    sysctls:\n      kernel.core_pattern: \"|/tmp/x\"\n",
            "    volumes:\n      - \"/:/host\"\n",
            "    volumes:\n      - \"/etc:/x\"\n",
            "    volumes:\n      - \"/usr:/x\"\n",
            "    volumes:\n      - \"/root:/x\"\n",
            "    volumes:\n      - \"/var/run/docker.sock:/var/run/docker.sock\"\n",
            "    volumes:\n      - \"/proc:/x\"\n",
            "    volumes:\n      - \"/sys:/x\"\n",
            "    volumes:\n      - \"/dev:/x\"\n",
            "    volumes:\n      - \"/volume1/@docker:/x\"\n",
            "    volumes:\n      - \"/volume1/web/../../etc:/x\"\n",
            "    volumes:\n      - \"./conf/../../x:/x\"\n",
            "    volumes:\n      - \"/volume1/${X}:/x\"\n",
            "    volumes:\n      - type: bind\n        source: /\n        target: /host\n",
            "    entrypoint: [\"sh\"]\n",
            "    env_file: /etc/shadow\n",
            "    user: root\n",
            "    ports:\n      - \"0.0.0.0:22:22\"\n",
            "    image: !reset null\n",
        ] {
            let text = base(extra);
            assert!(compose_yaml(&text).is_err(), "{text}");
        }
        assert!(compose_yaml(&base("")).is_ok());
        for whole in [
            "name: nc\nservices: {}\nvolumes:\n  x: {}\n",
            "name: nc\nservices: {}\nsecrets:\n  s:\n    file: /etc/shadow\n",
            "name: nc\nservices:\n  db: &a\n    image: x\n  other: *a\n",
            "name: nc\nservices:\n  db:\n    image: x\n    <<: {privileged: true}\n",
            "name: nc\nservices:\n  db:\n    network_mode: none\n    network_mode: host\n",
            "name: nc\nservices: {}\n---\nservices: {}\n",
            "include:\n  - /etc/x.yaml\nservices: {}\n",
        ] {
            assert!(compose_yaml(whole).is_err(), "{whole}");
        }
    }

    #[test]
    fn session_paths_for_every_redis_source() {
        for ok in [
            "unix:///volume1/docker/nc/sockets/redis/redis.sock?persistent=1&database=10&auth=@@NCM_SECRET:redis_password@@",
            "unix:///var/packages/redis/var/redis.sock?persistent=1&database=10&auth=@@NCM_SECRET:redis_password@@",
            "tcp://cache.example.com:6380?persistent=1&database=10&auth=@@NCM_SECRET:redis_external_password@@",
            "tcp://127.0.0.1:6379?persistent=1&database=2",
            "unix:///volume1/docker/nc/sockets/redis/redis.sock?auth=@@NCM_SECRET:redis_external_password@@&persistent=1&weight=1&database=10",
        ] {
            assert!(php_setting("session.save_path", ok).is_ok(), "{ok}");
        }
        for bad in [
            "unix:///run/synocached.sock?database=1",
            "unix:///volume1/@appstore/x/redis.sock",
            "tcp://cache.example.com:6380?database=1&prefix=x",
            "tcp://cache.example.com:6380?database=1&database=2",
            "tcp://cache.example.com:6380?auth=@@NCM_SECRET:db_root_password@@",
            "tcp://evil host:1",
        ] {
            assert!(php_setting("session.save_path", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn package_block_is_tight() {
        assert!(block_file(BlockFile::RedisPackageConf, &crate::config::redis::package_block(&ncm_api::Profile::default())).is_ok());
        for bad in [
            "loadmodule /tmp/x.so",
            "dir /etc",
            "dbfilename shadow",
            "rename-command CONFIG \"\"",
            "unixsocket /run/x.sock",
            "bind 0.0.0.0",
        ] {
            assert!(block_file(BlockFile::RedisPackageConf, bad).is_err(), "{bad}");
        }
    }
}
