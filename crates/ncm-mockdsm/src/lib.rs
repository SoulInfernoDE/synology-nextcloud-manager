//! A simulated NAS: DSM's sign-in, the `api.cgi` gateway and a root helper
//! that acts on fake data. It runs the real agent (API, jobs, plans,
//! checks), so contract tests and UI work need no Synology hardware.
//!
//! Accounts: `admin` (administrator, password `admin-password`) and
//! `viewer` (not an administrator, password `viewer-password`). The 2-step
//! code `123456` is needed for `admin` when [`Options::require_otp`] is set.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Form, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, post};
use ncm_agent::app::{App, HelperApi, PasswordCheck};
use ncm_agent::helper_client::HelperError;
use ncm_agent::localdsm::Check;
use ncm_agent::state::Paths;
use ncm_api::{InstanceKind, Observed, SystemFacts};
use ncm_core::protocol::Request;
use serde_json::{Value, json};
use tower::ServiceExt;

pub const ADMIN: &str = "admin";
pub const ADMIN_PASSWORD: &str = "admin-password";
pub const VIEWER: &str = "viewer";
pub const VIEWER_PASSWORD: &str = "viewer-password";
pub const OTP: &str = "123456";

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The package of SynoCommunity is installed, not the project's own.
    pub community: bool,
    pub require_otp: bool,
    /// The agent may pair with another mock over local HTTP (move tests).
    pub http_sources: bool,
    /// Nudges really go to Google (tests with a real Android device).
    pub real_push: bool,
}

/// Google's push service: what was sent, and what it answers.
#[derive(Debug, Clone, Default)]
pub struct Nudges(pub Arc<Mutex<(Vec<String>, Option<ncm_agent::push::Sent>)>>);

impl ncm_agent::push::Nudge for Nudges {
    fn send(&self, token: &str, authorization: &str) -> ncm_agent::push::Sent {
        assert!(authorization.starts_with("vapid t="), "{authorization}");
        let mut state = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.0.push(token.to_string());
        state.1.unwrap_or(ncm_agent::push::Sent::Ok)
    }
}

/// The fake system the helper acts on.
#[derive(Debug, Default)]
pub struct Nas {
    pub facts: SystemFacts,
    pub observed: Observed,
    /// Reading an installation fails (the helper or a container is down).
    pub observe_fails: bool,
    /// DSM takes no message about new problems.
    pub notify_held: bool,
    /// Every request the helper got, in order.
    pub requests: Vec<Request>,
    pub files: BTreeMap<String, String>,
    pub secrets: BTreeMap<String, bool>,
    pub cron: Option<ncm_api::CronTaskInfo>,
    /// SynoCommunity is one of Package Center's sources.
    pub synocommunity: bool,
    /// Compose file of a Redis (`cache`) and database (`db`) the user runs.
    pub own_compose: String,
    /// The user's service does not start with what is in its file now.
    pub own_start_fails: bool,
    pub own_backups: BTreeMap<String, String>,
    /// Move packages written, by folder, with their manifest.
    pub move_packages: BTreeMap<String, Value>,
    /// Files of package folders (written or fetched), by folder and name.
    pub package_files: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
    /// Import parts done, in order.
    pub imported: Vec<ncm_core::protocol::MoveImportPart>,
    /// The data folder here differs from the package's inventory.
    pub data_differs: bool,
    /// Database and Redis of the packaged installation are a Compose
    /// project of the user's own.
    pub foreign_project: bool,
    /// The packaged installation uses nginx and the Redis package.
    pub nginx_package: bool,
    /// The packaged installation's database is in the MariaDB 10 package.
    pub mariadb10_package: bool,
    /// The packaged installation runs in containers of the manager.
    pub docker_package: bool,
    /// Packages removed (names are never used twice).
    pub removed_packages: usize,
    /// Making a package fails (volume full, folder gone).
    pub export_fails: bool,
    /// An import stops at this part.
    pub import_fails: Option<ncm_core::protocol::MoveImportPart>,
    /// What the helper has on record of imports.
    pub import_records: Vec<Value>,
    /// What the logs hold.
    pub log: Vec<ncm_api::LogGroup>,
    /// Nextcloud's log and its copies, by file name: one entry a line.
    pub log_files: BTreeMap<String, Vec<String>>,
    /// Tags of the official images on Docker Hub, by repository.
    pub hub: BTreeMap<String, Vec<ncm_core::images::HubTag>>,
    /// The version each image brings.
    pub image_versions: BTreeMap<String, String>,
}

impl Nas {
    /// A fresh installation with Synology's defaults.
    pub fn fresh() -> Self {
        let mut o = Observed {
            installed: true,
            nextcloud_version: Some("35.0.3".into()),
            php_version: Some("8.4.28".into()),
            webroot: "/volume1/web/nextcloud".into(),
            datadirectory: Some("/volume1/nextcloud-data".into()),
            background_mode: Some("ajax".into()),
            open_basedir: Some("/proc/meminfo:/dev/urandom:/tmp/var/services/web:/volume1/web/nextcloud".into()),
            php_extensions_cli: vec!["curl".into(), "gd".into(), "intl".into()],
            php_extensions_fpm: vec!["curl".into(), "gd".into(), "intl".into(), "apcu".into()],
            php_cli_files: Some(vec![ncm_core::config::cli_ini::parse("php.ini", "memory_limit = 128M\napc.enable_cli = 0\n")]),
            redis_in_extension_list: Some(true),
            fpm: Some(ncm_api::FpmSettings {
                mode: "dynamic".into(),
                max_children: 20,
                start_servers: 2,
                min_spare_servers: 1,
                max_spare_servers: 3,
            }),
            web_service: Some(ncm_api::WebServiceInfo {
                id: "11111111-2222-3333-4444-555555555555".into(),
                backend: "apache".into(),
                php_profile: Some("Nextcloud".into()),
                php_profile_uuid: Some("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".into()),
                profile_shared_with: Vec::new(),
                connect_timeout: 60,
                read_timeout: 60,
                send_timeout: 60,
            }),
            portal: Some(ncm_api::PortalInfo {
                id: "99999999-8888-7777-6666-555555555555".into(),
                fqdn: "cloud.example.com".into(),
                https: true,
                hsts: false,
            }),
            permissions: Some(ncm_api::PermissionReport {
                webroot_owner: "http:http".into(),
                webroot_mode: "755".into(),
                config_mode: "644".into(),
                world_readable: 32000,
                hardened: false,
            }),
            eadir_in_webroot: 2,
            ..Observed::default()
        };
        o.system_config.insert("trusted_domains".into(), json!(["localhost"]));
        o.system_config.insert("overwrite.cli.url".into(), json!("http://localhost"));
        o.system_config.insert("dbtype".into(), json!("mysql"));
        o.system_config.insert("dbhost".into(), json!("localhost:/run/mysqld/mysqld10.sock"));
        o.php_fpm.insert("memory_limit".into(), "128M".into());
        o.php_fpm.insert("output_buffering".into(), "4096".into());
        o.php_fpm.insert("opcache.memory_consumption".into(), "128".into());
        o.php_fpm.insert("opcache.interned_strings_buffer".into(), "8".into());
        o.php_cli.insert("memory_limit".into(), "128M".into());
        o.sysctl.insert("vm.overcommit_memory".into(), "0".into());
        o.secrets.insert("dbpassword".into(), true);
        Self {
            synocommunity: false,
            observe_fails: false,
            notify_held: false,
            facts: SystemFacts {
                dsm_version: "7.3.2-86009".into(),
                model: "DS920+".into(),
                arch: "x86_64".into(),
                memory_mb: 8192,
                cpu_cores: 4,
                timezone: "Europe/Berlin".into(),
                php_versions: vec!["8.4".into()],
                php_packages: [("8.4".to_string(), "8.4.28-0052".to_string())].into(),
                php_backends: [("8.4".to_string(), 13)].into_iter().collect(),
                web_station: true,
                container_manager: true,
                apache24: true,
                redis_package: false,
                mariadb10_package: false,
                interfaces: vec!["eth0".into()],
                volumes: vec![ncm_api::VolumeInfo {
                    path: "/volume1".into(),
                    filesystem: "btrfs".into(),
                    free_bytes: 500_000_000_000,
                    total_bytes: 1_000_000_000_000,
                    ssd: false,
                }],
                timezone_label: "(GMT+01:00) Amsterdam, Berlin, Rome, Stockholm, Vienna".into(),
                timezone_group: vec!["Europe/Berlin".into(), "Europe/Amsterdam".into()],
                timezone_rules: Default::default(),
                dsm_https_port: 5001,
                external_address: "https://nas.example.com:5001".into(),
            },
            observed: o,
            ..Self::default()
        }
    }

    /// What a request changes in the fake system.
    fn apply(&mut self, request: &Request) -> Result<Value, HelperError> {
        if let Err(e) = ncm_core::protocol::precheck(request) {
            return Err(HelperError::Failed { code: "refused".into(), log: e.to_string() });
        }
        let ok = |v: Value| Ok(v);
        match request {
            Request::Ping => ok(json!({ "version": "mock", "protocol": ncm_core::protocol::VERSION })),
            Request::Facts => ok(serde_json::to_value(&self.facts).unwrap_or_default()),
            Request::Discover { .. } => ok(json!([{
                "instance": { "kind": "native", "path": "/volume1/web/nextcloud", "container": "", "php": "8.4" },
                "name": "nextcloud",
                "origin": "web-station:11111111-2222-3333-4444-555555555555",
            }])),
            Request::NotifyProblems { .. } => ok(json!({ "sent": !self.notify_held })),
            Request::Observe { .. } if self.observe_fails => Err(HelperError::Failed { code: "occ-status".into(), log: String::new() }),
            Request::Observe { instance, .. } => {
                if instance.kind != InstanceKind::Native || instance.path != self.observed.webroot {
                    return Err(HelperError::Failed { code: "not-nextcloud".into(), log: String::new() });
                }
                let mut o = self.observed.clone();
                o.cron_task = self.cron.clone();
                ok(serde_json::to_value(o).unwrap_or_default())
            }
            Request::Logs { seen, .. } => {
                let groups: Vec<&ncm_api::LogGroup> =
                    self.log.iter().filter(|g| seen.get(&g.key).is_none_or(|t| g.last.is_some_and(|l| l > *t))).collect();
                ok(json!({ "groups": groups }))
            }
            Request::LogFiles { .. } => {
                let file = |(name, lines): (&String, &Vec<String>)| {
                    let own = name == "nextcloud.log";
                    json!({
                        "id": if own { "nextcloud".into() } else { format!("copy:{name}") },
                        "kind": if own { "nextcloud" } else { "copy" },
                        "size": lines.iter().map(|l| l.len() + 1).sum::<usize>(),
                        "modified": 1,
                    })
                };
                ok(json!({ "files": self.log_files.iter().map(file).collect::<Vec<_>>(), "problem": "" }))
            }
            Request::LogRead { file, before, level, search, names, .. } => {
                use ncm_core::{logs::Source, logview};
                let name = file.strip_prefix("copy:").unwrap_or("nextcloud.log");
                let lines =
                    self.log_files.get(name).ok_or_else(|| HelperError::Failed { code: "log-missing".into(), log: String::new() })?;
                let f = logview::Filter { level: *level, search: search.to_lowercase(), names: *names, offset: 0 };
                let end = before.map_or(lines.len(), |b| usize::try_from(b).unwrap_or(0).min(lines.len()));
                let hits: Vec<usize> = (0..end).rev().filter(|n| logview::matches(Source::Nextcloud, &lines[*n], &f)).collect();
                let page: Vec<_> = hits.iter().take(logview::PAGE).map(|n| logview::render(Source::Nextcloud, &lines[*n], &f)).collect();
                ok(json!({ "entries": page, "next": (hits.len() > logview::PAGE).then(|| hits[logview::PAGE - 1]) }))
            }
            Request::LogClear { backup, .. } => {
                let old = self.log_files.insert("nextcloud.log".into(), Vec::new()).unwrap_or_default();
                let size: usize = old.iter().map(|l| l.len() + 1).sum();
                self.log.retain(|g| g.source != "nextcloud");
                if *backup {
                    self.log_files.insert("nextcloud.log-1766000000.gz".into(), old);
                }
                ok(json!({ "size": size, "copy": if *backup { "nextcloud.log-1766000000.gz" } else { "" } }))
            }
            Request::LogDelete { name, .. } => match self.log_files.remove(name) {
                Some(_) => ok(json!({ "removed": name })),
                None => Err(HelperError::Failed { code: "log-missing".into(), log: String::new() }),
            },
            Request::ReadFile { file } => ok(
                json!({ "content": self.files.get(&ncm_core::plan::file_key(file)).cloned().unwrap_or_default(), "exists": true, "managed": false }),
            ),
            Request::ReadBlock { file } => {
                ok(json!({ "content": self.files.get(&ncm_core::plan::block_key(*file)).cloned().unwrap_or_default() }))
            }
            Request::WriteFile { file, content, .. } => {
                if matches!(file, ncm_core::protocol::ManagedFile::PhpCliIni { .. }) {
                    use ncm_core::config::{cli_ini, php::CLI_INI_NAME};
                    let files = self.observed.php_cli_files.get_or_insert_default();
                    files.retain(|f| f.file != CLI_INI_NAME);
                    files.push(cli_ini::parse(CLI_INI_NAME, content));
                    files.sort_by_key(|f| (f.file != "php.ini", f.file.clone()));
                    for e in files.iter().flat_map(|f| f.extensions.clone()) {
                        if !self.observed.php_extensions_cli.contains(&e) {
                            self.observed.php_extensions_cli.push(e);
                        }
                    }
                    for key in ["memory_limit", "apc.enable_cli", "opcache.enable_cli", "date.timezone"] {
                        if let Some((v, _)) = cli_ini::effective(files, key) {
                            self.observed.php_cli.insert(key.into(), v.into());
                        }
                    }
                }
                self.files.insert(ncm_core::plan::file_key(file), content.clone());
                ok(json!({}))
            }
            Request::WriteBlock { file, body, .. } => {
                if *file == ncm_core::protocol::BlockFile::ApacheUserConf {
                    self.observed.apache_user_conf_managed = true;
                }
                if *file == ncm_core::protocol::BlockFile::Sysctl {
                    self.observed.sysctl_managed = true;
                    self.observed.sysctl.extend(ncm_core::config::sysctl::parse(body));
                    self.observed.sysctl_file.extend(ncm_core::config::sysctl::parse(body));
                }
                self.files.insert(ncm_core::plan::block_key(*file), body.clone());
                ok(json!({ "changed": true }))
            }
            Request::WebStation { call: ncm_core::protocol::WebStation::PhpProfile { profile, managed, keep }, .. } => {
                // As the helper does: change the stored profile, never replace it.
                let stored = if managed.is_empty() && !keep {
                    profile.clone()
                } else {
                    ncm_core::config::php::onto(self.observed.web_profile.as_ref(), profile.clone(), managed)
                };
                if let Some(list) = stored.get("extensions").and_then(Value::as_array) {
                    for e in list.iter().filter_map(Value::as_str).map(str::to_string) {
                        if !self.observed.php_extensions_fpm.contains(&e) {
                            self.observed.php_extensions_fpm.push(e);
                        }
                    }
                }
                if self.observed.web_profile.is_some() {
                    self.observed.web_profile = Some(stored);
                }
                if let Some(Value::Object(settings)) = profile.get("php_settings") {
                    for (k, v) in settings {
                        self.observed.php_fpm.insert(k.clone(), v.as_str().unwrap_or_default().trim_matches('"').to_string());
                    }
                }
                self.observed.open_basedir = profile.get("open_basedir").and_then(Value::as_str).map(str::to_string);
                if let Ok(f) = serde_json::from_value(profile.get("fpm_settings").cloned().unwrap_or_default()) {
                    self.observed.fpm = Some(f);
                }
                ok(json!({ "uuid": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee" }))
            }
            Request::WebStation { call: ncm_core::protocol::WebStation::OwnPhpProfile { name, .. }, .. } => {
                if let Some(w) = self.observed.web_service.as_mut() {
                    w.php_profile = Some(name.clone());
                    w.php_profile_uuid = Some("ffffffff-bbbb-cccc-dddd-eeeeeeeeeeee".into());
                    w.profile_shared_with.clear();
                }
                if let Some(p) = self.observed.web_profile.as_mut() {
                    p["profile_name"] = json!(name);
                }
                ok(json!({ "uuid": "ffffffff-bbbb-cccc-dddd-eeeeeeeeeeee", "name": name }))
            }
            Request::WebStation { call: ncm_core::protocol::WebStation::CreateService { .. }, .. } => {
                ok(json!({ "id": "4c1e2b9a-1111-4222-8333-444455556666" }))
            }
            Request::WebStation { .. } => ok(json!({})),
            Request::Occ { args, .. } if args.first().is_some_and(|a| a == "status") => {
                let status = json!({ "installed": true, "versionstring": "35.0.3", "needsDbUpgrade": false }).to_string();
                ok(json!({ "output": status }))
            }
            Request::Occ { args, .. } => {
                match args.first().map(String::as_str) {
                    Some("config:system:set") if args.len() >= 3 => {
                        let value = args.iter().find_map(|a| a.strip_prefix("--value=")).unwrap_or_default().to_string();
                        let key: Vec<&String> = args[1..].iter().take_while(|a| !a.starts_with("--")).collect();
                        if key.len() == 1 {
                            self.observed.system_config.insert(key[0].clone(), json!(value));
                        } else if key.len() == 2 && key[1].parse::<usize>().is_err() {
                            let entry = self.observed.system_config.entry(key[0].clone()).or_insert(json!({}));
                            if let Some(m) = entry.as_object_mut() {
                                m.insert(key[1].clone(), json!(value));
                            }
                        } else if key.len() == 2 && key[1].parse::<usize>().is_ok() {
                            let entry = self.observed.system_config.entry(key[0].clone()).or_insert(json!([]));
                            if let Some(a) = entry.as_array_mut() {
                                let i: usize = key[1].parse().unwrap_or(0);
                                while a.len() <= i {
                                    a.push(json!(""));
                                }
                                a[i] = json!(value);
                            }
                        }
                    }
                    Some("config:app:set") if args.len() >= 4 => {
                        let value = args.iter().find_map(|a| a.strip_prefix("--value=")).unwrap_or_default().to_string();
                        self.observed.app_config.insert(format!("{}.{}", args[1], args[2]), value);
                    }
                    Some("config:system:delete") if args.len() >= 2 => {
                        if args.len() == 2 {
                            self.observed.system_config.remove(&args[1]);
                        } else if let Some(Value::Object(m)) = self.observed.system_config.get_mut(&args[1]) {
                            m.remove(&args[2]);
                        }
                    }
                    Some(mode) if mode.starts_with("background:") => {
                        self.observed.background_mode = Some(mode.trim_start_matches("background:").into());
                    }
                    _ => {}
                }
                ok(json!({ "output": "ok" }))
            }
            Request::CronTask { spec } => {
                self.cron = Some(ncm_api::CronTaskInfo {
                    name: spec.name.clone(),
                    enabled: true,
                    command: spec.command.clone(),
                    interval_minutes: spec.interval_minutes,
                    mail_on_error: spec.mail_on_error,
                });
                ok(json!({ "id": 7 }))
            }
            Request::Permissions { .. } => {
                self.observed.permissions = Some(ncm_api::PermissionReport {
                    webroot_owner: "root:http".into(),
                    webroot_mode: "750".into(),
                    config_mode: "640".into(),
                    world_readable: 0,
                    hardened: true,
                });
                ok(json!({ "changed": 3 }))
            }
            Request::ListRedisExtension { .. } => {
                self.observed.redis_in_extension_list = Some(true);
                ok(json!({ "changed": true }))
            }
            Request::RemoveEaDir { .. } => {
                self.observed.eadir_in_webroot = 0;
                ok(json!({ "removed": 2 }))
            }
            Request::EnsureSecret { name } | Request::SetSecret { name, .. } => {
                self.secrets.insert(name.clone(), true);
                ok(json!({ "created": true }))
            }
            Request::Diagnostics => ok(json!({ "file": "diagnostic-report-1.tar.gz", "size": 10, "verified": true, "log": "" })),
            Request::Restore { backup } if self.own_backups.contains_key(backup) => {
                self.own_compose = self.own_backups.remove(backup).unwrap_or_default();
                if let Some(r) = self.observed.redis.as_mut() {
                    r.maxmemory = Some(0);
                }
                ok(json!({}))
            }
            Request::OwnServicePreview { kind, values, .. } | Request::OwnServiceApply { kind, values, .. } => {
                use ncm_core::own_service::{OwnContainer, OwnKind, apply, place, shown_diff};
                let file = "/volume1/docker/stack/compose.yaml".to_string();
                let redis = *kind == OwnKind::Redis;
                let c = OwnContainer {
                    command: vec![if redis { "redis-server" } else { "mariadbd" }.into()],
                    binds: Vec::new(),
                    project: "stack".into(),
                    service: if redis { "cache" } else { "db" }.into(),
                    config_files: vec![file.clone()],
                    ..OwnContainer::default()
                };
                let refused = |e: &str| HelperError::Failed { code: e.into(), log: String::new() };
                let after = place(*kind, &c, values).and_then(|p| apply(*kind, &c, &p, &self.own_compose, values)).map_err(refused)?;
                let digest = ncm_core::pairing::certificate_pin(format!("{}{after}", self.own_compose).as_bytes());
                if let Request::OwnServiceApply { digest: asked, backup, .. } = request {
                    if *asked != digest {
                        return Err(refused("own-changed"));
                    }
                    if self.own_start_fails {
                        return Err(refused("own-reverted"));
                    }
                    self.own_backups.insert(backup.clone(), std::mem::replace(&mut self.own_compose, after));
                    for (k, v) in values {
                        match (k.as_str(), self.observed.redis.as_mut(), self.observed.database.as_mut()) {
                            ("maxmemory", Some(r), _) => r.maxmemory = ncm_core::units::parse_redis_size(v),
                            ("maxmemory-policy", Some(r), _) => r.policy = Some(v.clone()),
                            (k, _, Some(d)) => {
                                let bytes = ncm_core::units::parse_size(v).map_or_else(|| v.clone(), |b| b.to_string());
                                d.variables.insert(k.into(), bytes);
                            }
                            _ => {}
                        }
                    }
                    return ok(json!({ "changed": true }));
                }
                ok(json!({
                    "container": if redis { "my-cache" } else { "my-db" },
                    "diff": if after == self.own_compose { String::new() } else { shown_diff(&self.own_compose, &after, &file) },
                    "file": file,
                    "digest": digest,
                }))
            }
            Request::RedisSources { .. } => ok(json!({
                "package_installed": true,
                "package_source": self.synocommunity,
                "candidates": [
                    { "kind": "dsm_internal", "name": "synocached", "host": "", "port": 0, "socket": "/run/synocached.sock", "usable": false,
                      "notes": ["redis-note-dsm-internal"], "version": null, "running": true, "password_set": false, "maxmemory": null, "policy": null },
                    { "kind": "package", "name": "redis", "host": "127.0.0.1", "port": 6379, "socket": "", "usable": true,
                      "notes": ["redis-note-no-password", "redis-note-noeviction", "redis-note-small", "redis-note-no-socket"],
                      "version": "8.12.0", "running": true, "password_set": false, "maxmemory": 67108864, "policy": "noeviction" }
                ]
            })),
            Request::AddSynoCommunity => {
                let added = !std::mem::replace(&mut self.synocommunity, true);
                ok(json!({ "added": added }))
            }
            Request::RedisCheck { .. } => ok(json!({ "pong": true })),
            Request::MoveExport { .. } if self.export_fails => {
                Err(HelperError::Failed { code: "target-missing".into(), log: String::new() })
            }
            Request::MoveExport { target_dir, kind, .. } => {
                let name = format!("ncm-move-{}", 1_766_000_000 + self.move_packages.len() + self.removed_packages);
                let dir = format!("{target_dir}/{name}");
                // Real bytes, one part over 4 MiB, so a copy goes in pieces.
                let sizes = [1000usize, (5 << 20) + 123, 2000, 300];
                let mut parts = BTreeMap::new();
                let mut files = Vec::new();
                for (i, (p, n)) in ncm_core::movepkg::PARTS.iter().zip(sizes).enumerate() {
                    let bytes: Vec<u8> = (0..n).map(|k| ((k * 7 + i * 13) % 251) as u8).collect();
                    files.push(json!({ "name": p, "size": n, "sha256": hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&bytes)) }));
                    parts.insert((*p).to_string(), bytes);
                }
                let manifest = json!({
                    "format": ncm_core::movepkg::FORMAT, "id": "0123456789abcdef", "kind": kind, "created_at": 1_766_000_000u64,
                    "manager_version": "mock", "runtime": "native", "nextcloud_version": "35.0.3", "php_version": "8.4",
                    "database": "mysql", "database_version": "11.8.9-MariaDB", "dsm_version": "7.3.2-86009",
                    "architecture": "x86_64", "files": files,
                });
                self.move_packages.insert(dir.clone(), manifest.clone());
                parts.insert(ncm_core::movepkg::MANIFEST.to_string(), serde_json::to_vec_pretty(&manifest).unwrap_or_default());
                self.package_files.insert(dir.clone(), parts);
                ok(json!({
                    "dir": dir, "name": name, "manifest": manifest, "complete": true,
                    "program": { "files": 25000, "bytes": 900_000_000u64, "links": 121, "skipped": 0 },
                    "inventory": { "folders": 3, "files": 120, "bytes": 5_000_000u64, "samples": 120, "marker": true },
                }))
            }
            Request::MovePackageInfo { dir } => {
                let Some(files) = self.package_files.get(dir) else {
                    return Err(HelperError::Failed { code: "move-package-missing".into(), log: String::new() });
                };
                let sizes: BTreeMap<&String, usize> = files.iter().map(|(k, v)| (k, v.len())).collect();
                let manifest: Value =
                    files.get(ncm_core::movepkg::MANIFEST).and_then(|m| serde_json::from_slice(m).ok()).unwrap_or(Value::Null);
                let complete = manifest["files"].as_array().is_some_and(|parts| {
                    parts.iter().all(|f| {
                        let name = f["name"].as_str().unwrap_or_default();
                        files.get(name).is_some_and(|b| {
                            b.len() as u64 == f["size"].as_u64().unwrap_or(0)
                                && hex::encode(<sha2::Sha256 as sha2::Digest>::digest(b)) == f["sha256"].as_str().unwrap_or_default()
                        })
                    })
                });
                ok(json!({ "manifest": manifest, "complete": complete, "problem": null, "sizes": sizes }))
            }
            Request::MovePackageWrite { dir, file, offset, data } => {
                use base64::Engine;
                let bytes = base64::engine::general_purpose::STANDARD.decode(data).unwrap_or_default();
                let f = self.package_files.entry(dir.clone()).or_default().entry(file.clone()).or_default();
                if f.len() as u64 != *offset {
                    return Err(HelperError::Failed { code: "move-offset".into(), log: f.len().to_string() });
                }
                f.extend_from_slice(&bytes);
                ok(json!({ "size": f.len() }))
            }
            Request::MoveInspect { dir, passphrase } => {
                if !self.move_packages.contains_key(dir) {
                    return Err(HelperError::Failed { code: "move-package-missing".into(), log: String::new() });
                }
                if passphrase.starts_with("wrong") {
                    return Err(HelperError::Failed { code: "move-passphrase".into(), log: String::new() });
                }
                let kind =
                    self.move_packages.get(dir).and_then(|m| m["kind"].as_str().map(str::to_string)).unwrap_or_else(|| "trial".into());
                let mut profile = ncm_api::Profile {
                    hostname: "cloud.example.test".into(),
                    paths: ncm_api::Paths { webroot: "/volume1/web/moved".into(), ..Default::default() },
                    ..Default::default()
                };
                if self.nginx_package {
                    profile.runtime.web_server = ncm_api::WebServer::Nginx;
                    profile.cache.kind = ncm_api::CacheKind::RedisPackage;
                }
                if self.docker_package {
                    profile.runtime.kind = ncm_api::RuntimeKind::Docker;
                    profile.paths.project = "/volume1/docker/moved".into();
                    profile.paths.webroot = "/volume1/docker/moved/html".into();
                    profile.paths.data = "/volume1/moved-data".into();
                    profile.paths.database = "/volume1/docker/moved/mariadb".into();
                    profile.paths.backups = "/volume1/docker/moved/backups".into();
                }
                if self.mariadb10_package {
                    profile.database.kind = ncm_api::DatabaseKind::Mariadb10Package;
                }
                ok(json!({
                    "kind": kind, "created_at": 1_766_000_000u64, "manager_version": "mock", "nextcloud_version": "35.0.3",
                    "php_version": "8.4", "database": "mysql", "database_version": "11.8.9-MariaDB", "dsm_version": "7.3.2-86009",
                    "architecture": "x86_64", "size": 4000, "hostname": "cloud.example.test",
                    "webroot": if self.docker_package { "/volume1/docker/moved/html" } else { "/volume1/web/moved" },
                    "app_port": if self.docker_package { 18080 } else { 0 },
                    "data": "/volume1/moved-data", "project": "/volume1/docker/moved",
                    "backend": if self.docker_package { "container" } else if self.nginx_package { "nginx" } else { "apache" }, "php_profile": "NC",
                    "hsts": true, "trusted_domains": ["cloud.example.test"], "secrets": ["db_password", "redis_password"],
                    "config_files": ["config.php"],
                    "project_files": if self.foreign_project { json!([]) } else { json!(["compose.yaml", ".env"]) },
                    "blocks": if self.nginx_package { json!(["redis_package_conf"]) } else { json!(["apache_user_conf"]) },
                    "cron_tasks": ["Nextcloud cron"], "apps": 51, "program_files": 28759, "program_bytes": 800_000_000u64,
                    "program_links": 121, "program_refused": 0, "database_bytes": 600_000, "data_folders": 3, "data_files": 81,
                    "data_bytes": 77_000_000u64, "data_marker": true, "checks": [],
                    "profile": profile,
                }))
            }
            Request::MoveImports => ok(json!({ "imports": self.import_records })),
            Request::MoveDiscard { .. } => ok(json!({ "removed": ["service", "containers", "program"] })),
            Request::MoveBack { .. } => {
                self.observed.maintenance = false;
                ok(json!({ "started_tasks": ["Nextcloud cron (mock)"] }))
            }
            Request::MoveImport { dir, part, .. } => {
                if !self.package_files.contains_key(dir) {
                    return Err(HelperError::Failed { code: "move-package-missing".into(), log: String::new() });
                }
                if self.import_fails == Some(*part) {
                    return Err(HelperError::Failed { code: "move-database-import".into(), log: String::new() });
                }
                self.imported.push(*part);
                match part {
                    ncm_core::protocol::MoveImportPart::DataCheck => ok(json!({
                        "present": true, "marker": true, "folders_expected": 3, "folders_missing": 0,
                        "folders_differ": u64::from(self.data_differs), "files_expected": 81, "files_found": 81,
                        "bytes_expected": 77_000_000u64, "bytes_found": 77_000_000u64, "samples": 81, "samples_differ": 0,
                        "matches": !self.data_differs,
                    })),
                    ncm_core::protocol::MoveImportPart::PhpProfile => {
                        ok(json!({ "uuid": "2fe24e96-58dc-418d-a3ee-844c0b944456", "name": "NC-moved" }))
                    }
                    ncm_core::protocol::MoveImportPart::Leftovers => ok(json!({
                        "external": [{ "mount": "/Photos", "path": "/volume1/photo" }],
                        "settings": [{ "app": "previewgenerator", "key": "path", "accounts": false, "count": 1 }],
                    })),
                    _ => ok(json!({})),
                }
            }
            Request::MovePackageRead { dir, file, offset, length } => {
                use base64::Engine;
                let Some(bytes) = self.package_files.get(dir).and_then(|f| f.get(file)) else {
                    return Err(HelperError::Failed { code: "move-package-missing".into(), log: String::new() });
                };
                let start = usize::try_from(*offset).unwrap_or(usize::MAX).min(bytes.len());
                let end = start.saturating_add(usize::try_from(*length).unwrap_or(0)).min(bytes.len());
                ok(json!({
                    "file": file, "offset": offset, "size": bytes.len(),
                    "data": base64::engine::general_purpose::STANDARD.encode(&bytes[start..end]), "eof": end >= bytes.len(),
                }))
            }
            Request::ImageTags { repo, .. } => match self.hub.get(repo.name()) {
                Some(tags) => ok(serde_json::to_value(tags).unwrap_or_default()),
                None => Err(HelperError::Failed { code: "hub-unreachable".into(), log: String::new() }),
            },
            Request::ServicePreview { kind, image, .. } | Request::ServiceApply { kind, image, .. } => {
                let service = if *kind == ncm_core::own_service::OwnKind::Redis {
                    ncm_api::ServiceKind::Cache
                } else {
                    ncm_api::ServiceKind::Database
                };
                let refused = |e: &str| HelperError::Failed { code: e.into(), log: String::new() };
                let current = self
                    .observed
                    .service_images
                    .iter()
                    .find(|i| i.service == service)
                    .cloned()
                    .ok_or_else(|| refused("own-problem-missing"))?;
                let digest = ncm_core::pairing::certificate_pin(format!("{}{image}", current.image).as_bytes());
                if let Request::ServiceApply { digest: asked, .. } = request {
                    if *asked != digest {
                        return Err(refused("own-changed"));
                    }
                    let version = self.image_versions.get(image).cloned().ok_or_else(|| refused("service-pull-failed"))?;
                    for i in self.observed.service_images.iter_mut().filter(|i| i.service == service) {
                        i.image.clone_from(image);
                    }
                    match service {
                        ncm_api::ServiceKind::Database => {
                            self.observed.database.as_mut().map(|d| d.version = Some(format!("{version}-MariaDB")))
                        }
                        ncm_api::ServiceKind::Cache => self.observed.redis.as_mut().map(|r| r.version = Some(version)),
                    };
                    return ok(json!({ "changed": true }));
                }
                let diff =
                    if current.image == *image { String::new() } else { format!("-    image: {}\n+    image: {image}\n", current.image) };
                ok(json!({ "container": current.container, "file": "/volume1/docker/stack/compose.yaml", "diff": diff, "digest": digest }))
            }
            Request::MovePackageDelete { dir } => match self.move_packages.remove(dir) {
                Some(_) => {
                    self.package_files.remove(dir);
                    self.removed_packages += 1;
                    ok(json!({ "removed": true }))
                }
                None => Err(HelperError::Failed { code: "move-package-missing".into(), log: String::new() }),
            },
            _ => ok(json!({})),
        }
    }
}

/// The fake helper.
pub struct MockHelper(pub Arc<Mutex<Nas>>);

impl HelperApi for MockHelper {
    fn call(&self, request: &Request, _timeout: Duration) -> Result<Value, HelperError> {
        let mut nas = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        nas.requests.push(request.clone());
        nas.apply(request)
    }
}

/// DSM's password check for the fake accounts.
pub struct MockPasswords {
    pub require_otp: bool,
}

impl PasswordCheck for MockPasswords {
    fn check(&self, user: &str, password: &str, otp: Option<&str>) -> Check {
        match (user, password) {
            (ADMIN, ADMIN_PASSWORD) if self.require_otp && otp.is_none() => Check::NeedsCode,
            (ADMIN, ADMIN_PASSWORD) if self.require_otp && otp != Some(OTP) => Check::WrongCode,
            (ADMIN, ADMIN_PASSWORD) | (VIEWER, VIEWER_PASSWORD) => Check::Ok,
            _ => Check::Wrong,
        }
    }
}

/// A running mock: address, the agent's state and the fake NAS.
pub struct Mock {
    pub addr: SocketAddr,
    pub nas: Arc<Mutex<Nas>>,
    pub app: Arc<App>,
    pub nudges: Nudges,
    _dir: tempfile::TempDir,
}

impl Mock {
    pub fn base(&self) -> String {
        format!("http://{}", self.addr)
    }
}

#[derive(Clone)]
struct Gateway {
    agent: Router,
    sessions: Arc<Mutex<BTreeMap<String, (String, String)>>>,
    options: Options,
}

/// Starts the mock on a free local port.
pub async fn start(options: Options) -> Mock {
    let dir = tempfile::tempdir().expect("temp dir");
    let paths = Paths { var: dir.path().to_path_buf() };
    let nas = Arc::new(Mutex::new(Nas::fresh()));
    let mut app = App::new(paths, Box::new(MockHelper(nas.clone())), Box::new(MockPasswords { require_otp: options.require_otp }));
    app.allow_http_sources = options.http_sources;
    let nudges = Nudges::default();
    if !options.real_push {
        app.nudge = Box::new(nudges.clone());
    }
    let app = Arc::new(app);
    let way = format!("{}/{{*path}}", ncm_api::gateway(ncm_api::PACKAGES[usize::from(options.community)]));
    let gateway = Gateway { agent: ncm_agent::server::router(app.clone()), sessions: Arc::new(Mutex::new(BTreeMap::new())), options };
    let router = Router::new().route("/webapi/entry.cgi", post(entry)).route(&way, any(api)).with_state(gateway);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    Mock { addr, nas, app, nudges, _dir: dir }
}

/// DSM's Web API: sign-in and the calls the helper setup makes.
async fn entry(State(g): State<Gateway>, headers: HeaderMap, Form(form): Form<BTreeMap<String, String>>) -> Response {
    let api = form.get("api").map(String::as_str).unwrap_or_default();
    let method = form.get("method").map(String::as_str).unwrap_or_default();
    match (api, method) {
        ("SYNO.API.Auth", "login") => {
            let user = form.get("account").cloned().unwrap_or_default();
            let pass = form.get("passwd").cloned().unwrap_or_default();
            let check = MockPasswords { require_otp: g.options.require_otp }.check(&user, &pass, form.get("otp_code").map(String::as_str));
            match check {
                Check::Ok => {
                    let sid = format!("sid-{}", g.sessions.lock().map(|s| s.len()).unwrap_or(0) + 1);
                    let token = format!("tok{sid}");
                    if let Ok(mut s) = g.sessions.lock() {
                        s.insert(sid.clone(), (user, token.clone()));
                    }
                    axum::Json(json!({ "success": true, "data": { "sid": sid, "synotoken": token } })).into_response()
                }
                Check::NeedsCode => axum::Json(json!({ "success": false, "error": { "code": 403 } })).into_response(),
                Check::WrongCode => axum::Json(json!({ "success": false, "error": { "code": 404 } })).into_response(),
                _ => axum::Json(json!({ "success": false, "error": { "code": 400 } })).into_response(),
            }
        }
        ("SYNO.Core.User.PasswordConfirm", "auth") => {
            let ok = session_user(&g, &headers).is_some() && form.get("password").is_some_and(|p| p.trim_matches('"') == ADMIN_PASSWORD);
            axum::Json(if ok {
                json!({ "success": true, "data": { "SynoConfirmPWToken": "confirm" } })
            } else {
                json!({ "success": false, "error": { "code": 400 } })
            })
            .into_response()
        }
        ("SYNO.Core.EventScheduler", "get") => axum::Json(json!({ "success": true, "data": {} })).into_response(),
        _ => axum::Json(json!({ "success": true, "data": {} })).into_response(),
    }
}

fn session_user(g: &Gateway, headers: &HeaderMap) -> Option<String> {
    let cookie = headers.get("cookie")?.to_str().ok()?;
    let sid = cookie.split(';').find_map(|c| c.trim().strip_prefix("id="))?;
    let token = headers.get("x-syno-token").and_then(|v| v.to_str().ok()).unwrap_or_default();
    let sessions = g.sessions.lock().ok()?;
    let (user, expected) = sessions.get(sid)?;
    (expected == token).then(|| user.clone())
}

/// The gateway: the same checks as `ncmanager cgi`, then the agent's router.
async fn api(State(g): State<Gateway>, method: Method, uri: Uri, headers: HeaderMap, body: Bytes) -> Response {
    let path = uri.path().split_once("/api.cgi").map_or("", |(_, p)| p).to_string();
    let target = match uri.query() {
        Some(q) => format!("{path}?{q}"),
        None => path.clone(),
    };
    let reply = |status: u16, body: Body, content_type: &str| {
        Response::builder()
            .status(StatusCode::OK)
            .header("x-ncm-status", status.to_string())
            .header("content-type", content_type)
            .body(body)
            .unwrap_or_default()
    };
    let deny = |status: u16, code: &str| {
        reply(status, Body::from(json!({ "code": code, "message": format!("error-{code}") }).to_string()), "application/json")
    };
    let client = headers.get("x-ncm-client").and_then(|v| v.to_str().ok()).unwrap_or_default();
    if client != "dsm-window" && client != "app" {
        return deny(403, "client-header");
    }
    if let (Some(origin), Some(host)) =
        (headers.get("origin").and_then(|v| v.to_str().ok()), headers.get("host").and_then(|v| v.to_str().ok()))
        && origin != format!("https://{host}")
        && origin != format!("http://{host}")
    {
        return deny(403, "origin");
    }
    let mut req = axum::http::Request::builder().method(method).uri(&target);
    for name in ["x-ncm-client", "x-ncm-device", "x-ncm-time", "x-ncm-nonce", "x-ncm-signature", "content-type"] {
        if let Some(v) = headers.get(name) {
            req = req.header(name, v);
        }
    }
    req = req.header("x-ncm-gw-remote", "127.0.0.1").header("x-ncm-gw-lang", "en");
    let open = path == "/api/v1/pair" || path == "/api/v1/openapi.json";
    if headers.get("x-ncm-device").is_none() && !open {
        let Some(user) = session_user(&g, &headers) else { return deny(401, "auth-missing") };
        if user != ADMIN {
            return deny(403, "not-admin");
        }
        req = req.header("x-ncm-gw-user", user).header("x-ncm-gw-admin", "1");
    }
    req = req.header("x-ncm-gw-url", "https://nas.example.com:5001/webman/3rdparty/NCManager/api.cgi");
    let Ok(request) = req.body(Body::from(body)) else { return deny(400, "invalid") };
    match g.agent.clone().oneshot(request).await {
        Ok(res) => {
            let status = res.status().as_u16();
            let content_type = res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("application/json").to_string();
            let bytes = http_body_util::BodyExt::collect(res.into_body()).await.map(|c| c.to_bytes()).unwrap_or_default();
            reply(status, Body::from(bytes), &content_type)
        }
        Err(_) => deny(503, "agent-unreachable"),
    }
}
