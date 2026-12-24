//! Reading the state of an installation. Only reads; secrets never leave
//! the PHP process that reads them: the probes report "set" or "not set".

use std::collections::BTreeMap;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use ncm_api::{
    CronTaskInfo, DatabaseInfo, DockerInfo, InstanceKind, Observed, PermissionReport, PortalInfo, RedisInfo, RuntimeStats, SetupCheck,
    WebServiceInfo,
};
use ncm_core::config::{blocks, php};
use ncm_core::protocol::InstanceRef;
use serde_json::Value;

use super::exec::Run;
use super::{fcgi, sys, tasks, webstation};

/// PHP that reads `config.php` and prints it without secrets, plus the
/// database and Redis facts it can read with those secrets.
pub const PROBE_CLI: &str = r#"
error_reporting(0);
$CONFIG = [];
include 'config/config.php';
function ncm_secret($k) { return (bool)preg_match('/(password|passwd|secret|salt|token|instanceid|privatekey|private_key|apikey|api_key|credentials)/i', (string)$k) || $k === 'mail_smtpname'; }
function ncm_scrub($v, &$secrets, $prefix) {
  if (!is_array($v)) return $v;
  $out = [];
  foreach ($v as $k => $x) {
    if (is_string($k) && ncm_secret($k)) { $secrets[$prefix . $k] = ($x !== '' && $x !== null); continue; }
    $out[$k] = ncm_scrub($x, $secrets, $prefix . $k . '.');
  }
  return $out;
}
$secrets = [];
$system = ncm_scrub($CONFIG, $secrets, '');
$r = ['system' => $system, 'secrets' => $secrets, 'php' => PHP_VERSION,
  'ini' => ['memory_limit' => ini_get('memory_limit'), 'apc.enable_cli' => ini_get('apc.enable_cli'), 'date.timezone' => ini_get('date.timezone'), 'opcache.enable_cli' => ini_get('opcache.enable_cli')],
  'ext' => get_loaded_extensions()];
try {
  $t = $CONFIG['dbtype'] ?? '';
  $h = $CONFIG['dbhost'] ?? 'localhost';
  if ($t === 'mysql') {
    $dsn = 'mysql:dbname=' . ($CONFIG['dbname'] ?? '');
    if (strpos($h, ':/') !== false) { $dsn .= ';unix_socket=' . substr($h, strpos($h, ':') + 1); }
    elseif (strpos($h, ':') !== false) { [$hh, $pp] = explode(':', $h, 2); $dsn .= ';host=' . $hh . ';port=' . $pp; }
    else { $dsn .= ';host=' . $h; }
    $pdo = new PDO($dsn, $CONFIG['dbuser'] ?? '', $CONFIG['dbpassword'] ?? '', [PDO::ATTR_TIMEOUT => 5]);
    $vars = [];
    foreach ($pdo->query("SHOW GLOBAL VARIABLES WHERE Variable_name IN ('transaction_isolation','tx_isolation','innodb_buffer_pool_size','max_connections','max_allowed_packet','character_set_server','collation_server','log_bin','binlog_format','binlog_expire_logs_seconds','expire_logs_days','slow_query_log','log_queries_not_using_indexes','tmp_table_size','time_zone','innodb_log_file_size','version_comment')") as $row) { $vars[$row[0]] = $row[1]; }
    $tables = [];
    foreach ($pdo->query("SELECT table_name, COALESCE(data_length,0)+COALESCE(index_length,0) FROM information_schema.tables WHERE table_schema = DATABASE() ORDER BY 2 DESC LIMIT 10") as $row) { $tables[] = [$row[0], (int)$row[1]]; }
    $count = [];
    foreach ($pdo->query("SHOW GLOBAL STATUS WHERE Variable_name IN ('Questions','Slow_queries','Uptime','Sort_rows','Handler_read_first','Handler_read_rnd','Handler_read_rnd_next')") as $row) { $count[$row[0]] = (int)$row[1]; }
    $r['db'] = ['kind' => 'mysql', 'version' => $pdo->query('SELECT VERSION()')->fetchColumn(), 'vars' => $vars, 'tables' => $tables, 'count' => $count];
  } elseif ($t === 'pgsql') {
    $dsn = 'pgsql:dbname=' . ($CONFIG['dbname'] ?? '');
    if ($h !== '' && $h[0] === '/') { $dsn .= ';host=' . $h; } elseif (strpos($h, ':') !== false) { [$hh, $pp] = explode(':', $h, 2); $dsn .= ';host=' . $hh . ';port=' . $pp; } else { $dsn .= ';host=' . $h; }
    $pdo = new PDO($dsn, $CONFIG['dbuser'] ?? '', $CONFIG['dbpassword'] ?? '');
    $r['db'] = ['kind' => 'pgsql', 'version' => $pdo->query('SHOW server_version')->fetchColumn(), 'vars' => [], 'tables' => []];
  }
} catch (Throwable $e) { $r['db_error'] = get_class($e); }
try {
  $c = $CONFIG['redis'] ?? null;
  if (is_array($c) && class_exists('Redis')) {
    $x = new Redis();
    $host = $c['host'] ?? '127.0.0.1';
    if (($c['port'] ?? 6379) == 0 || $host[0] === '/') { $x->connect($host); } else { $x->connect($host, (int)($c['port'] ?? 6379), 3); }
    if (!empty($c['password'])) { $x->auth($c['password']); }
    $i = $x->info();
    $hits = (int)($i['keyspace_hits'] ?? 0); $miss = (int)($i['keyspace_misses'] ?? 0);
    $r['redis'] = ['version' => $i['redis_version'] ?? null, 'used' => (int)($i['used_memory'] ?? 0), 'max' => (int)($i['maxmemory'] ?? 0), 'policy' => $i['maxmemory_policy'] ?? null, 'hit' => ($hits + $miss) > 0 ? $hits / ($hits + $miss) : null];
  }
} catch (Throwable $e) { $r['redis_error'] = get_class($e); }
echo "\n@@NCM@@" . json_encode($r);
"#;

/// PHP run inside the FPM pool.
pub const PROBE_FPM: &str = r#"<?php
error_reporting(0);
$keys = ['memory_limit','upload_max_filesize','post_max_size','max_execution_time','max_input_time','default_socket_timeout','output_buffering','opcache.enable','opcache.memory_consumption','opcache.interned_strings_buffer','opcache.max_accelerated_files','opcache.revalidate_freq','apc.enabled','apc.shm_size','session.save_handler','date.timezone','open_basedir','mysqli.default_socket','pdo_mysql.default_socket','upload_tmp_dir','sys_temp_dir'];
$ini = [];
foreach ($keys as $k) { $ini[$k] = ini_get($k); }
$o = function_exists('opcache_get_status') ? @opcache_get_status(false) : null;
$a = function_exists('apcu_sma_info') ? @apcu_sma_info(true) : null;
$out = ['ini' => $ini, 'ext' => get_loaded_extensions(), 'php' => PHP_VERSION];
if (is_array($o)) {
  $m = $o['memory_usage']; $s = $o['opcache_statistics']; $i = $o['interned_strings_usage'] ?? null;
  $total = $m['used_memory'] + $m['free_memory'] + $m['wasted_memory'];
  $out['opcache'] = ['used' => $total > 0 ? 100 * ($m['used_memory'] + $m['wasted_memory']) / $total : null,
    'hit' => $s['opcache_hit_rate'] ?? null, 'oom' => $s['oom_restarts'] ?? 0,
    'interned' => $i && $i['buffer_size'] > 0 ? 100 * $i['used_memory'] / $i['buffer_size'] : null];
}
if (is_array($a)) { $size = $a['seg_size'] * $a['num_seg']; $out['apcu'] = $size > 0 ? 100 * ($size - $a['avail_mem']) / $size : null; }
echo json_encode($out);
"#;

/// Removes passwords from ini values like `session.save_path`.
pub fn redact(value: &str) -> String {
    let re = regex::Regex::new(r"(?i)(auth|password|passwd)=([^&\s]+)").expect("static regex");
    super::files::mask(&re.replace_all(value, "$1=***"))
}

/// The ini files PHP's command line reads, in its order: `php.ini`, then
/// `conf.d` by name. Only read, never changed; passwords are masked.
pub fn php_cli_files(php: &str) -> Vec<ncm_api::CliIni> {
    let dir = PathBuf::from(ncm_core::config::php::cli_ini_dir(php));
    let mut paths: Vec<PathBuf> = dir.parent().map(|p| p.join("php.ini")).into_iter().collect();
    let mut found: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|d| d.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ini")).collect())
        .unwrap_or_default();
    found.sort();
    found.truncate(64);
    paths.extend(found);
    paths
        .iter()
        .filter_map(|path| {
            let text = super::files::read_nofollow(path);
            let name = path.file_name()?.to_string_lossy().into_owned();
            let mut file = ncm_core::config::cli_ini::parse(&name, &text);
            for v in file.values.values_mut() {
                *v = redact(v);
            }
            (!text.is_empty()).then_some(file)
        })
        .collect()
}

fn after_marker(text: &str) -> Option<Value> {
    let (_, json) = text.split_once("@@NCM@@")?;
    serde_json::from_str(json.trim()).ok()
}

/// Checks a native webroot (already resolved) before PHP runs in it and
/// answers the account to run as: `http`, never root or another user.
///
/// Symbolic links are not followed: `config`, `config/config.php` and `occ`
/// must be real entries. `config.php` (before the installation: the `config`
/// folder) must belong to `http`; `occ` to root or `http` (Nextcloud's own
/// layout or the hardened `root:http` one), so no other account can put code
/// there that runs as `http`.
pub fn check_webroot(real: &Path, http: (u32, u32)) -> Result<(u32, u32), String> {
    if http.0 == 0 || http.1 == 0 {
        return Err("owner-http".into());
    }
    let config = std::fs::symlink_metadata(real.join("config")).map_err(|_| "config-missing".to_string())?;
    if !config.file_type().is_dir() {
        return Err("config-not-folder".into());
    }
    let owner = match std::fs::symlink_metadata(real.join("config/config.php")) {
        Ok(m) if m.file_type().is_file() => m.uid(),
        Ok(_) => return Err("config-not-file".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => config.uid(),
        Err(e) => return Err(format!("config: {e}")),
    };
    if owner != http.0 {
        return Err("owner-not-http".into());
    }
    let occ = std::fs::symlink_metadata(real.join("occ")).map_err(|_| "occ-missing".to_string())?;
    if !occ.file_type().is_file() || !(occ.uid() == 0 || occ.uid() == http.0) {
        return Err("occ-owner".into());
    }
    Ok(http)
}

/// The resolved webroot of a native installation and the account `occ`
/// runs as (see [`check_webroot`]).
pub fn native_target(webroot: &str) -> Result<(String, (u32, u32)), String> {
    let real = std::fs::canonicalize(webroot).map_err(|e| format!("webroot: {e}"))?;
    let real_s = real.to_string_lossy().into_owned();
    if !ncm_core::validate::valid_volume_path(&real_s) {
        return Err("path-refused".into());
    }
    let http = sys::user("http").ok_or("no-http-user")?;
    let owner = check_webroot(&real, http)?;
    Ok((real_s, owner))
}

/// Account to run PHP as in a native installation (always `http`), if the
/// webroot passes [`check_webroot`].
pub fn owner(webroot: &str) -> Option<(u32, u32)> {
    native_target(webroot).ok().map(|(_, o)| o)
}

/// A container instance names a container that belongs to its folder: the
/// compose project folder or the folder mounted as `/var/www/html`. So the
/// agent cannot point `docker exec` at any other container.
pub fn check_container(i: &InstanceRef) -> Result<(), String> {
    if !ncm_core::protocol::valid_container(&i.container) {
        return Err("container-refused".into());
    }
    let out = Run::new("/usr/local/bin/docker", ["inspect", "--type", "container", &i.container]).timeout(30).run();
    let c = serde_json::from_str::<Value>(&out.stdout).ok().and_then(|v| v.get(0).cloned()).ok_or("container-missing")?;
    if container_belongs(&c, &i.path) { Ok(()) } else { Err("container-refused".into()) }
}

/// Whether `docker inspect` output `c` shows a container of `path`.
pub fn container_belongs(c: &Value, path: &str) -> bool {
    let same = |p: &str| {
        p == path || {
            let a = std::fs::canonicalize(p).ok();
            a.is_some() && a == std::fs::canonicalize(path).ok()
        }
    };
    let working_dir = c.pointer("/Config/Labels/com.docker.compose.project.working_dir").and_then(Value::as_str);
    let html = c.get("Mounts").and_then(Value::as_array).and_then(|m| {
        m.iter()
            .find(|m| m.get("Destination").and_then(Value::as_str) == Some("/var/www/html"))
            .and_then(|m| m.get("Source"))
            .and_then(Value::as_str)
    });
    working_dir.is_some_and(same) || html.is_some_and(same)
}

fn refused(reason: String) -> super::exec::Output {
    super::exec::Output { stderr: format!("owner: {reason}"), ..Default::default() }
}

/// Runs PHP code in the installation as its owner, with the memory and
/// APCu settings occ gets.
pub fn php_code(i: &InstanceRef, code: &str, timeout: u64) -> super::exec::Output {
    php_code_with(i, code, timeout, true)
}

/// Runs PHP code with the plain CLI settings, as `occ` sees them when an
/// admin runs it by hand (for the CLI checks).
pub fn php_code_plain(i: &InstanceRef, code: &str, timeout: u64) -> super::exec::Output {
    php_code_with(i, code, timeout, false)
}

fn php_code_with(i: &InstanceRef, code: &str, timeout: u64, overrides: bool) -> super::exec::Output {
    match i.kind {
        InstanceKind::Native => {
            let (root, (uid, gid)) = match native_target(&i.path) {
                Ok(t) => t,
                Err(e) => return refused(e),
            };
            let bin = php::php_binary(&i.php);
            let args: Vec<&str> =
                if overrides { vec!["-d", "memory_limit=1G", "-d", "apc.enable_cli=1", "-r", code] } else { vec!["-r", code] };
            Run::new(&bin, args).cwd(&root).user(uid, gid).timeout(timeout).run()
        }
        _ => {
            if let Err(e) = check_container(i) {
                return refused(e);
            }
            Run::new("/usr/local/bin/docker", ["exec", "-u", "www-data", "-w", "/var/www/html", &i.container, "php", "-r", code])
                .timeout(timeout)
                .run()
        }
    }
}

/// Runs a PHP script given on standard input, as the installation's PHP
/// would (as `http`, or in the app container). Values in the script never
/// show up in the process list.
pub fn php_stdin(i: &InstanceRef, script: &str, timeout: u64) -> super::exec::Output {
    match i.kind {
        InstanceKind::Native => {
            let (root, (uid, gid)) = match native_target(&i.path) {
                Ok(t) => t,
                Err(e) => return refused(e),
            };
            let bin = php::php_binary(&i.php);
            Run::new(&bin, ["--"]).cwd(&root).user(uid, gid).stdin(script.as_bytes().to_vec()).timeout(timeout).run()
        }
        _ => {
            if let Err(e) = check_container(i) {
                return refused(e);
            }
            Run::new("/usr/local/bin/docker", ["exec", "-i", "-u", "www-data", "-w", "/var/www/html", &i.container, "php"])
                .stdin(script.as_bytes().to_vec())
                .timeout(timeout)
                .run()
        }
    }
}

/// Nextcloud refuses to start because PHP lacks the module of a cache that
/// `config.php` names.
fn cache_module_missing(text: &str) -> bool {
    text.contains("OC\\Memcache\\") && text.contains("matching PHP module installed")
}

/// Runs `occ` with arguments.
pub fn occ(i: &InstanceRef, args: &[String], timeout: u64) -> super::exec::Output {
    match i.kind {
        InstanceKind::Native => {
            let (root, (uid, gid)) = match native_target(&i.path) {
                Ok(t) => t,
                Err(e) => return refused(e),
            };
            let bin = php::php_binary(&i.php);
            let run = |extensions: &[&str]| {
                let mut full = vec!["-d".to_string(), "memory_limit=1G".into(), "-d".into(), "apc.enable_cli=1".into()];
                for e in extensions {
                    full.extend(["-d".to_string(), format!("extension={e}.so")]);
                }
                full.extend([format!("{root}/occ"), "--no-interaction".into()]);
                full.extend(args.iter().cloned());
                Run::new(&bin, full).cwd(&root).user(uid, gid).timeout(timeout).run()
            };
            let out = run(&[]);
            if out.ok() || !cache_module_missing(&out.text()) {
                return out;
            }
            // The ini file that loaded APCu or Redis is gone: occ stopped
            // before it did anything. Without this the check would fail too,
            // and nobody would learn what is missing.
            let files = php_cli_files(&i.php);
            let missing: Vec<&str> = ncm_core::config::cli_ini::EXTENSIONS
                .iter()
                .copied()
                .filter(|e| !files.iter().any(|f| f.extensions.iter().any(|x| x == e)))
                .collect();
            if missing.is_empty() { out } else { run(&missing) }
        }
        _ => {
            if let Err(e) = check_container(i) {
                return refused(e);
            }
            let mut full = vec![
                "exec".to_string(),
                "-u".into(),
                "www-data".into(),
                i.container.clone(),
                "php".into(),
                "occ".into(),
                "--no-interaction".into(),
            ];
            full.extend(args.iter().cloned());
            Run::new("/usr/local/bin/docker", full).timeout(timeout).run()
        }
    }
}

fn json_in(text: &str) -> Option<Value> {
    let start = text.find(['{', '['])?;
    serde_json::from_str(&text[start..]).ok()
}

fn str_map(v: Option<&Value>) -> BTreeMap<String, String> {
    v.and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(k, v)| {
                    (k.clone(), v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, str::to_string))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn ext_list(v: Option<&Value>) -> Vec<String> {
    let mut list: Vec<String> = v
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_ascii_lowercase().replace("zend opcache", "opcache"))).collect())
        .unwrap_or_default();
    list.sort();
    list
}

/// Reads everything the checks need.
pub fn observe(i: &InstanceRef, deep: bool) -> Result<Observed, String> {
    let mut o = Observed { webroot: i.path.clone(), ..Observed::default() };
    if i.kind == InstanceKind::Native {
        let real = std::fs::canonicalize(&i.path).map_err(|e| format!("webroot: {e}"))?;
        if !real.join("occ").is_file() || !real.join("config/config.php").is_file() {
            return Err("not-nextcloud".into());
        }
        // An installation of a package runs as that package's account.
        if let Err(e) = native_target(&i.path)
            && e == "owner-not-http"
        {
            return Err(e);
        }
    }
    // occ status
    let status = occ(i, &["status".into(), "--output=json".into()], 60);
    let s = json_in(&status.stdout).ok_or_else(|| format!("occ-status: {}", ncm_core::secrets::mask_and_shorten(&status.text(), 300)))?;
    o.installed = s.get("installed").and_then(Value::as_bool).unwrap_or(false);
    o.nextcloud_version = s.get("versionstring").and_then(Value::as_str).map(str::to_string);
    o.maintenance = s.get("maintenance").and_then(Value::as_bool).unwrap_or(false);
    o.needs_db_upgrade = s.get("needsDbUpgrade").and_then(Value::as_bool).unwrap_or(false);

    // config without secrets, database, Redis, CLI facts
    let probe = php_code_plain(i, PROBE_CLI, 60);
    if let Some(p) = after_marker(&probe.stdout) {
        if let Some(Value::Object(sys)) = p.get("system") {
            o.system_config = sys.clone().into_iter().collect();
        }
        o.secrets = p
            .get("secrets")
            .and_then(Value::as_object)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_bool().unwrap_or(false))).collect())
            .unwrap_or_default();
        o.datadirectory = o.system_config.get("datadirectory").and_then(Value::as_str).map(str::to_string);
        o.php_version = p.get("php").and_then(Value::as_str).map(str::to_string);
        o.php_cli = str_map(p.get("ini"));
        o.php_extensions_cli = ext_list(p.get("ext"));
        if i.kind == InstanceKind::Native {
            o.php_cli_files = Some(php_cli_files(&i.php));
        }
        if let Some(db) = p.get("db") {
            o.database = Some(DatabaseInfo {
                kind: db.get("kind").and_then(Value::as_str).unwrap_or_default().into(),
                version: db.get("version").and_then(Value::as_str).map(str::to_string),
                socket: o
                    .system_config
                    .get("dbhost")
                    .and_then(Value::as_str)
                    .filter(|h| h.contains('/'))
                    .map(|h| h.split_once(':').map_or(h, |x| x.1).to_string()),
                variables: str_map(db.get("vars")),
                largest_tables: db
                    .get("tables")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|t| Some((t.get(0)?.as_str()?.to_string(), t.get(1)?.as_u64()?))).collect())
                    .unwrap_or_default(),
                counters: db
                    .get("count")
                    .and_then(Value::as_object)
                    .map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_u64()?))).collect())
                    .unwrap_or_default(),
                ..DatabaseInfo::default()
            });
        }
        o.database_error = p
            .get("db_error")
            .and_then(Value::as_str)
            .map(|e| e.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '\\').take(80).collect());
        if let Some(r) = p.get("redis") {
            o.redis = Some(RedisInfo {
                version: r.get("version").and_then(Value::as_str).map(str::to_string),
                socket: o
                    .system_config
                    .get("redis")
                    .and_then(|x| x.get("host"))
                    .and_then(Value::as_str)
                    .filter(|h| h.starts_with('/'))
                    .map(str::to_string),
                password_set: o.secrets.get("redis.password").copied().unwrap_or(false),
                used_memory: r.get("used").and_then(Value::as_u64),
                maxmemory: r.get("max").and_then(Value::as_u64),
                policy: r.get("policy").and_then(Value::as_str).map(str::to_string),
                hit_rate: r.get("hit").and_then(Value::as_f64),
            });
        }
    }

    // App config, background jobs
    let apps = occ(i, &["config:list".into(), "--output=json".into()], 120);
    if let Some(v) = json_in(&apps.stdout)
        && let Some(Value::Object(map)) = v.get("apps")
    {
        for (app, values) in map {
            if let Value::Object(values) = values {
                for (k, x) in values {
                    if ncm_core::secrets::is_secret_key(k) {
                        continue;
                    }
                    let text = x.as_str().map_or_else(|| x.to_string(), str::to_string);
                    if text.len() <= 256 {
                        o.app_config.insert(format!("{app}.{k}"), text);
                    }
                }
            }
        }
    }
    // Nextcloud's default when nothing is set is AJAX.
    o.background_mode = Some(o.app_config.get("core.backgroundjobs_mode").cloned().unwrap_or_else(|| "ajax".into()));
    o.last_cron = o.app_config.get("core.lastcron").and_then(|v| v.parse().ok());
    let list = occ(i, &["app:list".into(), "--output=json".into()], 60);
    if let Some(Value::Object(enabled)) = json_in(&list.stdout).and_then(|v| v.get("enabled").cloned()) {
        o.apps_enabled = enabled.keys().cloned().collect();
    }

    if i.kind == InstanceKind::Native {
        native_surroundings(i, &mut o);
        o.permissions = permissions(&i.path, o.datadirectory.as_deref());
        o.eadir_in_webroot = count_eadir(Path::new(&i.path));
    } else {
        o.docker = docker_info(&i.container);
    }
    (o.own_redis, o.own_database, o.service_images) = super::own::look(&o, if i.kind == InstanceKind::Docker { &i.container } else { "" });
    o.sysctl = sysctl_values();
    let own = std::fs::read_to_string(ncm_core::config::sysctl::FILE).unwrap_or_default();
    o.sysctl_managed = own.contains(blocks::BEGIN);
    o.sysctl_file = ncm_core::config::sysctl::parse(&own)
        .into_iter()
        .filter(|(k, _)| ncm_core::config::sysctl::ALLOWED.contains(&k.as_str()))
        .map(|(k, v)| (k, v.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect();
    o.cron_task = tasks::find_cron(i);

    if deep {
        let checks = occ(i, &["setupchecks".into(), "--output=json".into()], 300);
        if let Some(Value::Object(map)) = json_in(&checks.stdout) {
            for (category, items) in map {
                if let Value::Object(items) = items {
                    for (name, item) in items {
                        let severity = item.get("severity").and_then(Value::as_str).unwrap_or_default();
                        if severity == "success" || severity == "info" {
                            continue;
                        }
                        o.setup_checks.push(SetupCheck {
                            category: category.clone(),
                            name: name.clone(),
                            severity: severity.into(),
                            description: ncm_core::secrets::mask_and_shorten(
                                item.get("description").and_then(Value::as_str).unwrap_or_default(),
                                300,
                            ),
                        });
                    }
                }
            }
        }
        for cmd in ["db:add-missing-indices", "db:add-missing-columns", "db:add-missing-primary-keys"] {
            let out = occ(i, &[cmd.into(), "--dry-run".into()], 300);
            for line in out.stdout.lines() {
                let l = line.trim();
                if l.starts_with("Adding") || l.contains("missing") && !l.contains("Done") && !l.contains("No missing") {
                    o.db_missing.push(ncm_core::secrets::mask_and_shorten(l, 200));
                }
            }
        }
        let integrity = occ(i, &["integrity:check-core".into(), "--output=json".into()], 300);
        let t = integrity.stdout.trim();
        o.integrity_ok = Some(t.is_empty() || t == "[]" || t == "{}");
    }
    Ok(o)
}

fn native_surroundings(i: &InstanceRef, o: &mut Observed) {
    let Some(found) = webstation::service_for_root(&i.path) else { return };
    o.web_service = Some(WebServiceInfo {
        id: found.id.clone(),
        backend: found.backend_name.clone(),
        php_profile: found.php_profile_name.clone(),
        php_profile_uuid: found.php_profile_uuid.clone(),
        profile_shared_with: found
            .php_profile_uuid
            .as_ref()
            .map(|uuid| {
                webstation::services()
                    .into_iter()
                    .filter(|s| s.id != found.id && s.php_profile_uuid.as_ref() == Some(uuid))
                    .map(|s| s.root)
                    .collect()
            })
            .unwrap_or_default(),
        connect_timeout: found.connect_timeout,
        read_timeout: found.read_timeout,
        send_timeout: found.send_timeout,
    });
    if let Some(p) = webstation::portal_for_service(&found.id) {
        o.portal = Some(PortalInfo { id: p.id, fqdn: p.fqdn, https: p.https, hsts: p.hsts });
    }
    if let Some(profile) = found.php_profile_uuid.as_deref().and_then(webstation::php_profile) {
        o.fpm = serde_json::from_value(profile.get("fpm_settings").cloned().unwrap_or(Value::Null)).ok();
        o.php_extensions_fpm = ext_list(profile.get("extensions"));
        o.open_basedir = profile.get("open_basedir").and_then(Value::as_str).map(str::to_string);
        o.web_profile = Some(stored_profile(&profile));
        for (k, v) in str_map(profile.get("php_settings")) {
            o.php_fpm.insert(k, redact(&v));
        }
        // The pool itself knows the effective values.
        if let Some(uuid) = &found.php_profile_uuid
            && let Some(probe) = fpm_probe(uuid)
        {
            for (k, v) in str_map(probe.get("ini")) {
                if k == "open_basedir" {
                    o.open_basedir = Some(v);
                } else {
                    o.php_fpm.insert(k, redact(&v));
                }
            }
            let ext = ext_list(probe.get("ext"));
            if !ext.is_empty() {
                o.php_extensions_fpm = ext;
            }
            o.runtime = Some(RuntimeStats {
                opcache_used_percent: probe.pointer("/opcache/used").and_then(Value::as_f64),
                opcache_hit_rate: probe.pointer("/opcache/hit").and_then(Value::as_f64),
                opcache_oom_restarts: probe.pointer("/opcache/oom").and_then(Value::as_u64),
                interned_used_percent: probe.pointer("/opcache/interned").and_then(Value::as_f64),
                apcu_used_percent: probe.get("apcu").and_then(Value::as_f64),
            });
        }
        if let Some(v) = &o.php_version {
            o.redis_in_extension_list = redis_in_extension_list(v);
        }
    }
    let apache = std::fs::read_to_string(ncm_core::config::apache::USER_CONF).unwrap_or_default();
    o.apache_user_conf_managed = apache.contains(blocks::BEGIN);
    let mut web_conf = apache;
    if let Some(path) = ncm_core::config::nginx::user_conf_path(&found.id) {
        let nginx = std::fs::read_to_string(path).unwrap_or_default();
        o.nginx_user_conf_managed = nginx.contains("Written by Manager for Nextcloud");
        if found.backend_name == "nginx" {
            web_conf = nginx;
        }
    }
    o.web_conf = ncm_core::parts::read_web_conf(&web_conf);
}

/// Runs the probe in the pool: a temporary file outside the webroot.
/// A Web Station profile as stored, for plans: what Web Station answers
/// about the account and errors dropped, secrets masked.
fn stored_profile(profile: &Value) -> Value {
    let mut p = profile.clone();
    if let Some(o) = p.as_object_mut() {
        for k in ["error", "user", "group"] {
            o.remove(k);
        }
        if let Some(Value::Object(settings)) = o.get_mut("php_settings") {
            for v in settings.values_mut() {
                if let Some(s) = v.as_str() {
                    *v = Value::String(redact(s));
                }
            }
        }
        if let Some(Value::String(d)) = o.get_mut("profile_desc") {
            *d = super::files::mask(d);
        }
    }
    p
}

fn fpm_probe(uuid: &str) -> Option<Value> {
    if !ncm_core::config::nginx::valid_service_id(uuid) {
        return None;
    }
    let socket = format!("/run/php-fpm/php-{uuid}.sock");
    let dir = "/var/services/tmp";
    let name = format!("{dir}/ncm-probe-{}.php", crate::auth::random_token(9).replace(['-', '_'], "x"));
    let (_, http_gid) = sys::user("http").unwrap_or((1023, 1023));
    super::files::write_file(Path::new(&name), PROBE_FPM.as_bytes(), 0o640, 0, http_gid).ok()?;
    let result = fcgi::request(&socket, &name);
    let _ = std::fs::remove_file(&name);
    result.ok().and_then(|body| serde_json::from_str(body.trim()).ok())
}

/// Whether the PHP package's `extension_list.json` names `redis`.
pub fn redis_in_extension_list(php_version: &str) -> Option<bool> {
    let (major, minor) = ncm_core::versions::major_minor(php_version)?;
    let dir = super::files::php_package(&format!("{major}.{minor}"))?;
    ncm_core::config::extension_list::has_redis(&super::files::read_nofollow(&dir.join(ncm_core::config::extension_list::FILE)))
}

pub fn volumes() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir("/")
        .map(|d| {
            d.filter_map(Result::ok)
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .filter(|n| n.starts_with("volume") && n[6..].chars().all(|c| c.is_ascii_digit()) && n.len() > 6)
                .map(|n| format!("/{n}"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn sysctl_values() -> BTreeMap<String, String> {
    ncm_core::config::sysctl::ALLOWED
        .iter()
        .filter_map(|k| {
            let path = format!("/proc/sys/{}", k.replace('.', "/"));
            let v = std::fs::read_to_string(path).ok()?;
            Some(((*k).to_string(), v.split_whitespace().collect::<Vec<_>>().join(" ")))
        })
        .collect()
}

/// Owner and modes of the webroot; counts files others can read.
pub fn permissions(webroot: &str, data: Option<&str>) -> Option<PermissionReport> {
    let root = std::fs::metadata(webroot).ok()?;
    let config = std::fs::metadata(format!("{webroot}/config/config.php")).ok()?;
    let name = |uid: u32| sys::user_name(uid).unwrap_or_else(|| uid.to_string());
    let group = |gid: u32| {
        std::fs::read_to_string("/etc/group")
            .ok()
            .and_then(|t| {
                t.lines().find_map(|l| {
                    let f: Vec<&str> = l.split(':').collect();
                    (f.len() > 2 && f[2] == gid.to_string()).then(|| f[0].to_string())
                })
            })
            .unwrap_or_else(|| gid.to_string())
    };
    let mut world_readable = 0u32;
    let mut stack = vec![std::path::PathBuf::from(webroot)];
    let mut seen = 0u32;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.filter_map(Result::ok) {
            seen += 1;
            if seen > 200_000 {
                break;
            }
            let path = e.path();
            // The data folder has its own rules; .htaccess must stay readable.
            if data.is_some_and(|d| path.starts_with(d)) || (dir.as_path() == Path::new(webroot) && e.file_name() == "data") {
                continue;
            }
            if e.file_name() == ".htaccess" {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.permissions().mode() & 0o004 != 0 {
                world_readable += 1;
            }
            if meta.is_dir() {
                stack.push(path);
            }
        }
    }
    let webroot_mode = format!("{:o}", root.permissions().mode() & 0o777);
    let config_mode = format!("{:o}", config.permissions().mode() & 0o777);
    let owner = format!("{}:{}", name(root.uid()), group(root.gid()));
    let hardened = root.uid() == 0 && webroot_mode == "750" && (config_mode == "640" || config_mode == "600") && world_readable == 0;
    Some(PermissionReport { webroot_owner: owner, webroot_mode, config_mode, world_readable, hardened })
}

/// `@eaDir` folders below the webroot (they break the integrity check).
pub fn count_eadir(root: &Path) -> u32 {
    let mut count = 0;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.filter_map(Result::ok) {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                if e.file_name() == "@eaDir" {
                    count += 1;
                } else if e.file_name() != "data" {
                    stack.push(e.path());
                }
            }
        }
    }
    count
}

fn docker_info(container: &str) -> Option<DockerInfo> {
    let out = Run::new("/usr/local/bin/docker", ["inspect", container]).timeout(30).run();
    let v: Value = serde_json::from_str(&out.stdout).ok()?;
    let c = v.get(0)?;
    Some(DockerInfo {
        project: c.pointer("/Config/Labels/com.docker.compose.project").and_then(Value::as_str).map(str::to_string),
        container: container.into(),
        image: c.pointer("/Config/Image").and_then(Value::as_str).unwrap_or_default().into(),
        running: c.pointer("/State/Running").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// Reads the cron task info of an installation (for the API).
pub fn cron_info(task: &tasks::Task) -> CronTaskInfo {
    CronTaskInfo {
        name: task.name.clone(),
        enabled: task.enabled,
        command: task.command.clone(),
        interval_minutes: task.interval_minutes,
        mail_on_error: task.mail_on_error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTTP: (u32, u32) = (1023, 1023);

    #[test]
    fn a_missing_cache_module_is_recognized() {
        assert!(cache_module_missing(
            "An unhandled exception has been thrown:\nOCP\\HintException: [0]: Memcache OC\\Memcache\\Redis not available for \
             distributed cache (Is the matching PHP module installed and enabled?)"
        ));
        assert!(!cache_module_missing("An unhandled exception has been thrown:\nRedisException: Connection refused"));
    }

    fn me() -> (u32, u32) {
        (rustix::process::getuid().as_raw(), rustix::process::getgid().as_raw())
    }

    /// A webroot owned by the test's own account, which stands in for `http`.
    fn webroot() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("occ"), "<?php").unwrap();
        std::fs::create_dir(dir.path().join("config")).unwrap();
        std::fs::write(dir.path().join("config/config.php"), "<?php $CONFIG = [];").unwrap();
        dir
    }

    #[test]
    fn webroot_of_http_is_accepted() {
        let dir = webroot();
        let me = me();
        if me.0 == 0 {
            return;
        }
        assert_eq!(check_webroot(dir.path(), me), Ok(me));
        // Before the installation: the config folder decides.
        std::fs::remove_file(dir.path().join("config/config.php")).unwrap();
        assert_eq!(check_webroot(dir.path(), me), Ok(me));
    }

    #[test]
    fn other_owners_and_links_are_refused() {
        let dir = webroot();
        let me = me();
        if me.0 == 0 {
            return;
        }
        // config.php of another account than http
        assert_eq!(check_webroot(dir.path(), HTTP), Err("owner-not-http".into()));
        // http must never be root
        assert_eq!(check_webroot(dir.path(), (0, 0)), Err("owner-http".into()));
        assert_eq!(check_webroot(dir.path(), (me.0, 0)), Err("owner-http".into()));
        // config.php as a link to a file of another account
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join("config.php"), "<?php").unwrap();
        std::fs::remove_file(dir.path().join("config/config.php")).unwrap();
        std::os::unix::fs::symlink(other.path().join("config.php"), dir.path().join("config/config.php")).unwrap();
        assert_eq!(check_webroot(dir.path(), me), Err("config-not-file".into()));
        // config folder as a link
        std::fs::remove_dir_all(dir.path().join("config")).unwrap();
        std::os::unix::fs::symlink(other.path(), dir.path().join("config")).unwrap();
        assert_eq!(check_webroot(dir.path(), me), Err("config-not-folder".into()));
        // occ as a link
        std::fs::remove_file(dir.path().join("config")).unwrap();
        std::fs::create_dir(dir.path().join("config")).unwrap();
        assert_eq!(check_webroot(dir.path(), me), Ok(me));
        std::fs::remove_file(dir.path().join("occ")).unwrap();
        std::os::unix::fs::symlink(other.path().join("config.php"), dir.path().join("occ")).unwrap();
        assert_eq!(check_webroot(dir.path(), me), Err("occ-owner".into()));
    }

    #[test]
    fn containers_must_belong_to_the_instance() {
        let c = serde_json::json!({
            "Config": { "Labels": { "com.docker.compose.project.working_dir": "/volume1/docker/nc" } },
            "Mounts": [ { "Source": "/volume1/docker/nc/html", "Destination": "/var/www/html" } ]
        });
        assert!(container_belongs(&c, "/volume1/docker/nc"));
        assert!(container_belongs(&c, "/volume1/docker/nc/html"));
        assert!(!container_belongs(&c, "/volume1/docker/other"));
        assert!(!container_belongs(&serde_json::json!({ "Config": {} }), "/volume1/docker/nc"));
    }
}
