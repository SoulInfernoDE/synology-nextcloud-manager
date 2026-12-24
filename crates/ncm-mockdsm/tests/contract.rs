//! API contract tests: the client crate against the real agent behind a
//! simulated DSM. Every answer is checked against the OpenAPI document.

use std::sync::Arc;

use ncm_client::{Client, Error, SoftwareKey};
use ncm_mockdsm::{ADMIN, ADMIN_PASSWORD, OTP, Options, VIEWER, VIEWER_PASSWORD, start};
use serde_json::{Value, json};

/// Checks a JSON value against a schema of the OpenAPI document.
fn conforms(schema_name: &str, value: &Value) {
    let doc = ncm_agent::openapi::document();
    let schema = json!({
        "$ref": format!("#/components/schemas/{schema_name}"),
        "components": doc["components"],
    });
    let validator = jsonschema::draft202012::new(&schema).expect("schema compiles");
    let errors: Vec<String> = validator.iter_errors(value).map(|e| format!("{} at {}", e, e.instance_path)).collect();
    assert!(errors.is_empty(), "{schema_name}: {errors:?}\n{value}");
}

fn conforms_list(schema_name: &str, value: &Value) {
    for item in value.as_array().expect("array") {
        conforms(schema_name, item);
    }
}

async fn admin(base: &str) -> Client {
    Client::sign_in(base, None, ADMIN, ADMIN_PASSWORD, None).await.expect("sign in")
}

async fn wait_job(client: &Client, id: &str) -> Value {
    for _ in 0..200 {
        let job = client.call("GET", &format!("/api/v1/jobs/{id}"), None).await.unwrap().body;
        if ["done", "failed", "paused", "cancelled"].contains(&job["state"].as_str().unwrap_or_default()) {
            conforms("Job", &job);
            return job;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("job {id} did not finish");
}

#[tokio::test(flavor = "multi_thread")]
async fn sign_in_rules() {
    let mock = start(Options { require_otp: true, ..Options::default() }).await;
    let base = mock.base();
    assert!(matches!(Client::sign_in(&base, None, ADMIN, "wrong", None).await, Err(Error::SignIn(400))));
    assert!(matches!(Client::sign_in(&base, None, ADMIN, ADMIN_PASSWORD, None).await, Err(Error::CodeNeeded)));
    assert!(matches!(Client::sign_in(&base, None, ADMIN, ADMIN_PASSWORD, Some("000000")).await, Err(Error::SignIn(404))));
    let ok = Client::sign_in(&base, None, ADMIN, ADMIN_PASSWORD, Some(OTP)).await.expect("with code");
    // App clients need remote access: switched off by default.
    let off = ok.call("GET", "/api/v1/info", None).await.unwrap();
    assert_eq!(off.status, 403);
    assert_eq!(off.body["code"], "auth-remote-off");
    conforms("ApiError", &off.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn gateway_checks() {
    let mock = start(Options::default()).await;
    let http = reqwest_like(mock.base());
    // No client header: refused before anything else.
    let (status, body) = http("GET", "/api/v1/info", None, &[]).await;
    assert_eq!((status, body["code"].as_str()), (403, Some("client-header")));
    // A foreign origin is refused.
    let (status, body) = http("GET", "/api/v1/info", None, &[("x-ncm-client", "dsm-window"), ("origin", "https://evil.example.org")]).await;
    assert_eq!((status, body["code"].as_str()), (403, Some("origin")));
    // No session.
    let (status, _) = http("GET", "/api/v1/info", None, &[("x-ncm-client", "dsm-window")]).await;
    assert_eq!(status, 401);
    // Not an administrator.
    let viewer = Client::sign_in(&mock.base(), None, VIEWER, VIEWER_PASSWORD, None).await.unwrap();
    // The viewer's session is valid in DSM, but the gateway refuses it.
    let answer = viewer.call("GET", "/api/v1/instances", None).await.unwrap();
    assert!(answer.status == 403, "{answer:?}");
    // The OpenAPI document is public and describes itself.
    let (status, doc) = http("GET", "/api/v1/openapi.json", None, &[("x-ncm-client", "app")]).await;
    assert_eq!(status, 200);
    assert_eq!(doc["openapi"], "3.1.0");
}

/// A tiny HTTP helper for requests the client crate would never send.
#[allow(clippy::type_complexity)]
fn reqwest_like(
    base: String,
) -> impl Fn(
    &'static str,
    &'static str,
    Option<Value>,
    &[(&'static str, &'static str)],
) -> std::pin::Pin<Box<dyn std::future::Future<Output = (u16, Value)>>> {
    move |method, path, body, headers| {
        let url = format!("{base}{}{path}", ncm_client::GATEWAY);
        let headers: Vec<(String, String)> = headers.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect();
        Box::pin(async move {
            let addr = url.trim_start_matches("http://").split('/').next().unwrap().to_string();
            let path = format!("/{}", url.trim_start_matches("http://").split_once('/').unwrap().1);
            let body_text = body.map(|b| b.to_string()).unwrap_or_default();
            let mut request =
                format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n", body_text.len());
            for (k, v) in headers {
                request.push_str(&format!("{k}: {v}\r\n"));
            }
            request.push_str("\r\n");
            request.push_str(&body_text);
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut stream = tokio::net::TcpStream::connect(&addr).await.unwrap();
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut raw = Vec::new();
            stream.read_to_end(&mut raw).await.unwrap();
            let text = String::from_utf8_lossy(&raw).to_string();
            let status = text.lines().find_map(|l| l.strip_prefix("x-ncm-status: ")).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
            let body = text.split("\r\n\r\n").nth(1).unwrap_or_default();
            // Chunked bodies: take the JSON part.
            let json_start = body.find(['{', '[']).unwrap_or(0);
            let json_end = body.rfind(['}', ']']).map_or(body.len(), |e| e + 1);
            (status, serde_json::from_str(&body[json_start..json_end]).unwrap_or(Value::Null))
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn check_plan_apply_cycle() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let info = c.call("GET", "/api/v1/info", None).await.unwrap();
    assert_eq!(info.status, 200);
    conforms("Info", &info.body);

    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    conforms("Job", &job.body);
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");

    let list = c.call("GET", "/api/v1/instances", None).await.unwrap().body;
    conforms_list("InstanceSummary", &list);
    let id = list[0]["id"].as_str().unwrap().to_string();
    assert_eq!(list[0]["adopted"], false);
    assert_eq!(list[0]["health"], "problem");

    let detail = c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body;
    conforms("InstanceDetail", &detail);
    let ids: Vec<&str> =
        detail["findings"].as_array().unwrap().iter().filter(|f| f["severity"] != "ok").map(|f| f["id"].as_str().unwrap()).collect();
    for expected in ["upd.cron_task", "sec.open_basedir_typo", "perf.php_memory", "perf.output_buffering", "sec.https", "upd.eadir"] {
        assert!(ids.contains(&expected), "{expected} missing in {ids:?}");
    }

    // Plans need an adopted installation.
    let refused = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({ "findings": [] }))).await.unwrap();
    assert_eq!((refused.status, refused.body["code"].as_str()), (400, Some("not-adopted")));
    let profile = c.call("POST", &format!("/api/v1/instances/{id}/adopt?template=recommended"), None).await.unwrap();
    assert_eq!(profile.status, 200);
    conforms("Profile", &profile.body);

    let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({ "findings": [] }))).await.unwrap();
    assert_eq!(plan.status, 200, "{plan:?}");
    conforms("Plan", &plan.body);
    assert!(plan.body["needs_step_up"].as_bool().unwrap(), "every change needs the password");
    let titles: Vec<&str> = plan.body["changes"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
    for t in ["change-php-profile", "change-php-cli", "change-apache-conf", "change-cron-task", "change-permissions", "change-eadir"] {
        assert!(titles.contains(&t), "{t} missing in {titles:?}");
    }
    // Diffs never contain a secret value; placeholders at most.
    assert!(!plan.body.to_string().contains("admin-password"));

    let plan_id = plan.body["id"].as_str().unwrap();
    let refused = c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({ "plan": plan_id }))).await.unwrap();
    assert_eq!((refused.status, refused.body["code"].as_str()), (403, Some("step-up-required")));
    let wrong = c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": "nope" }))).await.unwrap();
    assert_eq!((wrong.status, wrong.body["code"].as_str()), (401, Some("step-up-wrong")));
    let up = c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    assert_eq!(up.status, 200);
    conforms("StepUpAnswer", &up.body);

    let job = c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({ "plan": plan_id }))).await.unwrap();
    assert_eq!(job.status, 200, "{job:?}");
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    let steps: Vec<&str> = done["steps"].as_array().unwrap().iter().map(|s| s["key"].as_str().unwrap()).collect();
    assert_eq!(steps.first(), Some(&"step-backup-config"));
    assert!(steps.contains(&"step-maintenance-on") && steps.contains(&"step-maintenance-off"));

    // Every request the helper got passed its own checks, and the fixed
    // findings are gone after the check at the end.
    let requests = mock.nas.lock().unwrap().requests.clone();
    for r in &requests {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
    }
    let detail = c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body;
    let open: Vec<&str> = detail["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["severity"] == "critical" || f["severity"] == "warning")
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    for fixed in [
        "upd.cron_task",
        "sec.open_basedir_typo",
        "perf.php_memory",
        "perf.output_buffering",
        "sec.https",
        "upd.eadir",
        "perf.cli_extensions",
    ] {
        assert!(!open.contains(&fixed), "{fixed} still open: {open:?}");
    }

    let backups = c.call("GET", &format!("/api/v1/instances/{id}/backups"), None).await.unwrap().body;
    conforms_list("Backup", &backups);
    assert_eq!(backups[0]["id"], plan_id);
    let audit = c.call("GET", "/api/v1/audit", None).await.unwrap().body;
    conforms_list("AuditEntry", &audit);
    assert!(audit.as_array().unwrap().iter().any(|e| e["action"] == "apply"));
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_page_switches_redis_and_undoes_it() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    wait_job(&c, job.body["id"].as_str().unwrap()).await;
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    let check = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
    wait_job(&c, check.body["id"].as_str().unwrap()).await;

    // Adopted as it is: no Redis yet.
    let adopted = c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap();
    assert_eq!(adopted.status, 200, "{adopted:?}");
    conforms("Profile", &adopted.body);
    assert_eq!(adopted.body["cache"]["kind"], "apcu_only");

    // The target state: adopted as it is, the small PHP memory is the
    // user's choice; after a check that is a note, not a warning.
    let check = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
    wait_job(&c, check.body["id"].as_str().unwrap()).await;
    let report = c.call("GET", &format!("/api/v1/instances/{id}/settings"), None).await.unwrap();
    assert_eq!(report.status, 200, "{report:?}");
    conforms("SettingsReport", &report.body);
    let mem = report.body["settings"].as_array().unwrap().iter().find(|x| x["key"] == "php.memory_limit").unwrap().clone();
    assert_eq!((mem["applied"].as_bool(), mem["own_choice"].as_bool()), (Some(true), Some(true)), "{mem}");
    let detail = c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body;
    let f = detail["findings"].as_array().unwrap().iter().find(|f| f["id"] == "perf.php_memory").unwrap().clone();
    assert_eq!((f["severity"].as_str(), f["own_choice"].as_bool()), (Some("info"), Some(true)), "{f}");
    // A target that is not applied yet is counted, and stays a warning.
    let mut want = adopted.body.clone();
    want["php"]["memory_limit"] = json!("2G");
    let saved = c.call("PUT", &format!("/api/v1/instances/{id}/profile"), Some(want)).await.unwrap();
    assert_eq!(saved.body["ok"], true, "{saved:?}");
    let report = c.call("GET", &format!("/api/v1/instances/{id}/settings"), None).await.unwrap().body;
    assert!(report["not_applied"].as_u64().unwrap() >= 1);
    let check = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
    wait_job(&c, check.body["id"].as_str().unwrap()).await;
    let detail = c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body;
    let f = detail["findings"].as_array().unwrap().iter().find(|f| f["id"] == "perf.php_memory").unwrap().clone();
    assert_eq!(f["own_choice"], false, "{f}");
    assert_ne!(f["severity"], "ok");
    // Applying the saved target and undoing it brings back the target from
    // before the save.
    c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    let stored = c.call("GET", &format!("/api/v1/instances/{id}/profile"), None).await.unwrap().body;
    let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({ "profile": stored, "areas": ["php"] }))).await.unwrap();
    assert_eq!(plan.status, 200, "{plan:?}");
    let plan_id = plan.body["id"].as_str().unwrap().to_string();
    let job = c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({ "plan": plan_id }))).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let undo = c.call("POST", &format!("/api/v1/instances/{id}/restore"), Some(json!({ "backup": plan_id }))).await.unwrap();
    assert_eq!(wait_job(&c, undo.body["id"].as_str().unwrap()).await["state"], "done");
    let back = c.call("GET", &format!("/api/v1/instances/{id}/profile"), None).await.unwrap().body;
    assert_eq!(back["php"]["memory_limit"], adopted.body["php"]["memory_limit"]);
    // An unknown time zone is refused by the NAS-side check.
    let mut bad = adopted.body.clone();
    bad["php"]["timezone"] = json!("Mars/Olympus_Mons");
    let v = c.call("POST", "/api/v1/validate", Some(bad)).await.unwrap().body;
    assert_eq!(v["ok"], false, "{v}");
    c.call("PUT", &format!("/api/v1/instances/{id}/profile"), Some(adopted.body.clone())).await.unwrap();

    // Redis on the NAS: DSM's own is shown but never usable.
    let redis = c.call("GET", "/api/v1/redis", None).await.unwrap();
    assert_eq!(redis.status, 200);
    conforms("RedisSources", &redis.body);
    let dsm = redis.body["candidates"].as_array().unwrap().iter().find(|x| x["kind"] == "dsm_internal").unwrap();
    assert_eq!(dsm["usable"], false);

    // The settings page: PHP memory, phone region, Redis from the package
    // for locking, the shared cache and sessions.
    let mut p = adopted.body.clone();
    p["php"]["memory_limit"] = json!("2G");
    p["nextcloud"]["default_phone_region"] = json!("DE");
    p["cache"]["kind"] = json!("redis_package");
    p["cache"]["distributed"] = json!(true);
    p["cache"]["locking"] = json!(true);
    p["cache"]["maxmemory_policy"] = json!("noeviction");
    p["php"]["sessions_in_redis"] = json!(true);
    p["php"]["extensions"].as_array_mut().unwrap().push(json!("redis"));
    let v = c.call("POST", "/api/v1/validate", Some(p.clone())).await.unwrap();
    assert_eq!(v.body["ok"], true, "{v:?}");
    let plan = c
        .call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({ "profile": p, "areas": ["php", "nextcloud", "redis"] })))
        .await
        .unwrap();
    assert_eq!(plan.status, 200, "{plan:?}");
    conforms("Plan", &plan.body);
    let titles: Vec<&str> = plan.body["changes"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
    let at = |t: &str| titles.iter().position(|x| *x == t).unwrap_or_else(|| panic!("{t} missing in {titles:?}"));
    // Start and check the new Redis, then config.php, then PHP, then check again.
    assert!(at("change-redis-package") < at("change-redis-package-restart"));
    assert!(at("change-redis-package-restart") < at("change-redis-check"));
    assert!(at("change-redis-check") < at("change-nc-cache"));
    assert!(at("change-nc-cache") < at("change-php-profile"));
    assert!(at("change-php-profile") < at("change-redis-verify"));
    assert!(titles.contains(&"change-nc-system"));
    // Only what the page shows changes: no permissions, no web server.
    assert!(!titles.iter().any(|t| ["change-permissions", "change-apache-conf", "change-eadir"].contains(t)), "{titles:?}");
    let text = plan.body.to_string();
    assert!(text.contains("session.save_path") && text.contains("@@NCM_SECRET:redis_password@@"));

    c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    let plan_id = plan.body["id"].as_str().unwrap().to_string();
    let job = c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({ "plan": plan_id }))).await.unwrap();
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    let stored = c.call("GET", &format!("/api/v1/instances/{id}/profile"), None).await.unwrap().body;
    assert_eq!((stored["cache"]["kind"].as_str(), stored["php"]["memory_limit"].as_str()), (Some("redis_package"), Some("2G")));
    {
        let nas = mock.nas.lock().unwrap();
        let cfg = &nas.observed.system_config;
        assert_eq!(cfg["memcache.locking"], json!("\\OC\\Memcache\\Redis"));
        assert_eq!(cfg["redis"]["host"], json!(ncm_core::config::redis::PACKAGE_SOCKET));
        for r in &nas.requests {
            ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
        }
    }

    // Undo brings the old profile back.
    let undo = c.call("POST", &format!("/api/v1/instances/{id}/restore"), Some(json!({ "backup": plan_id }))).await.unwrap();
    assert_eq!(undo.status, 200, "{undo:?}");
    let done = wait_job(&c, undo.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    let back = c.call("GET", &format!("/api/v1/instances/{id}/profile"), None).await.unwrap().body;
    assert_eq!(back["cache"]["kind"], "apcu_only");

    // Keeping a setting: it is no longer offered until the recommendation changes.
    let report = c.call("GET", &format!("/api/v1/instances/{id}/settings"), None).await.unwrap().body;
    if let Some(key) = report["settings"].as_array().unwrap().iter().find(|x| x["own_choice"] == true).and_then(|x| x["key"].as_str()) {
        let kept = c.call("POST", &format!("/api/v1/instances/{id}/keep"), Some(json!({ "key": key }))).await.unwrap();
        assert_eq!(kept.status, 200, "{kept:?}");
        let again = c.call("GET", &format!("/api/v1/instances/{id}/settings"), None).await.unwrap().body;
        let x = again["settings"].as_array().unwrap().iter().find(|x| x["key"] == key).unwrap().clone();
        assert_eq!(x["kept"], true, "{x}");
    }

    // SynoCommunity as package source: seen, added once, then kept.
    assert_eq!(c.call("GET", "/api/v1/redis", None).await.unwrap().body["package_source"], false);
    for added in [true, false] {
        let r = c.call("POST", "/api/v1/package-sources/synocommunity", None).await.unwrap();
        assert_eq!((r.status, r.body["added"].as_bool()), (200, Some(added)), "{r:?}");
    }
    assert_eq!(c.call("GET", "/api/v1/redis", None).await.unwrap().body["package_source"], true);

    // The password of an external Redis: step-up and plain characters only.
    let pw = c.call("PUT", "/api/v1/redis/password", Some(json!({ "password": "s3cret&x" }))).await.unwrap();
    assert_eq!((pw.status, pw.body["code"].as_str()), (400, Some("redis-password-invalid")));
    let pw = c.call("PUT", "/api/v1/redis/password", Some(json!({ "password": "s3cret-ok" }))).await.unwrap();
    assert_eq!(pw.status, 200, "{pw:?}");
    assert!(!pw.body.to_string().contains("s3cret"));
}

/// A single improvement plans only its own value, even when the target
/// differs in others too.
#[tokio::test(flavor = "multi_thread")]
async fn a_single_improvement_plans_only_its_value() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let mut p = c.call("GET", &format!("/api/v1/instances/{id}/profile"), None).await.unwrap().body;
    p["php"]["memory_limit"] = json!("2G");
    p["php"]["opcache_memory_mb"] = json!(333);
    for k in ["memory_limit", "opcache.memory_consumption"] {
        p["kept"]["php_ini"].as_object_mut().unwrap().remove(k);
    }
    let diff = |plan: &Value| {
        plan["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["diff"].as_str().unwrap_or_default().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let whole = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({"profile": p, "areas": ["php"]}))).await.unwrap();
    assert_eq!(whole.status, 200, "{}", whole.body);
    assert!(diff(&whole.body).contains("+opcache.memory_consumption = 333"), "{}", diff(&whole.body));
    let single = c
        .call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({"profile": p, "areas": ["php"], "only": ["php.memory_limit"]})))
        .await
        .unwrap();
    assert_eq!(single.status, 200, "{}", single.body);
    conforms("Plan", &single.body);
    let d = diff(&single.body);
    assert!(d.contains("+memory_limit = 2G") && !d.contains("opcache.memory_consumption = 333"), "{d}");
}

/// A move package: step-up, a passphrase that is never stored, a target
/// outside the installation, a job, the list and removal.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_package_is_made_listed_and_removed() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let path = format!("/api/v1/instances/{id}/move-packages");

    let made = c.call("POST", "/api/v1/move/passphrase", None).await.unwrap();
    assert_eq!(made.status, 200);
    conforms("MovePassphrase", &made.body);
    let pass = made.body["passphrase"].as_str().unwrap().to_string();
    assert!(ncm_core::movepkg::valid_passphrase(&pass), "{pass}");
    let again = c.call("POST", "/api/v1/move/passphrase", None).await.unwrap().body;
    assert_ne!(again["passphrase"], made.body["passphrase"]);

    let body = |target: &str, pass: &str| Some(json!({ "target_dir": target, "passphrase": pass }));
    let refused = c.call("POST", &path, body("/volume1/backup", &pass)).await.unwrap();
    assert_eq!((refused.status, refused.body["code"].as_str()), (403, Some("step-up-required")));
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    for (target, pass, code) in [
        ("/volume1/backup", "too short", "move-passphrase-invalid"),
        ("/volume1/web/nextcloud/backup", pass.as_str(), "move-target-invalid"),
        ("/volume1/@appstore/x", pass.as_str(), "move-target-invalid"),
        ("relative/path", pass.as_str(), "move-target-invalid"),
    ] {
        let answer = c.call("POST", &path, body(target, pass)).await.unwrap();
        assert_eq!((answer.status, answer.body["code"].as_str()), (400, Some(code)), "{target}");
        conforms("ApiError", &answer.body);
    }
    let job = c.call("POST", &path, body("/volume1/backup", &pass)).await.unwrap();
    assert_eq!(job.status, 200, "{job:?}");
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(done["kind"], "move-export");
    assert_eq!(done["result"]["dir"], "/volume1/backup/ncm-move-1766000000");
    // The passphrase is nowhere but in the helper's request.
    assert!(!done.to_string().contains(&pass));
    for entry in std::fs::read_dir(mock.app.paths.jobs()).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(!text.contains(&pass), "passphrase stored in a job");
    }
    assert!(!std::fs::read_to_string(mock.app.paths.state()).unwrap().contains(&pass), "passphrase stored in the state");
    let audit = c.call("GET", "/api/v1/audit", None).await.unwrap().body;
    assert!(!audit.to_string().contains(&pass));
    assert!(audit.as_array().unwrap().iter().any(|e| e["action"] == "move-export"));
    let requests = mock.nas.lock().unwrap().requests.clone();
    let export = requests.iter().find(|r| matches!(r, ncm_core::protocol::Request::MoveExport { .. })).expect("export request");
    ncm_core::protocol::precheck(export).unwrap();
    if let ncm_core::protocol::Request::MoveExport { kind, profile, .. } = export {
        assert_eq!(*kind, ncm_core::movepkg::PackageKind::Trial);
        assert!(profile.is_some(), "the target goes into the package");
    }

    let list = c.call("GET", &path, None).await.unwrap().body;
    conforms_list("MovePackage", &list);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!((list[0]["complete"].as_bool(), list[0]["kind"].as_str()), (Some(true), Some("trial")));
    assert!(list[0]["size"].as_u64().unwrap() > 5 << 20);

    // Pieces of the package files for another NAS; nothing else is read.
    let name = list[0]["name"].as_str().unwrap().to_string();
    let chunk = c.call("GET", &format!("{path}/{name}/files/manifest.json?offset=0"), None).await.unwrap();
    assert_eq!(chunk.status, 200, "{chunk:?}");
    conforms("MoveChunk", &chunk.body);
    assert_eq!(chunk.body["eof"].as_bool(), Some(true));
    assert!(chunk.body["size"].as_u64().unwrap() > 100);
    for bad in ["config.php", "..", "other.age"] {
        let refused = c.call("GET", &format!("{path}/{name}/files/{bad}"), None).await.unwrap();
        assert_ne!(refused.status, 200, "{bad}");
    }
    assert_eq!(c.call("GET", &format!("{path}/ncm-move-1/files/manifest.json"), None).await.unwrap().status, 404);

    // Checking the package on this NAS: a job whose result holds no secret.
    let inspect = |dir: &str, pass: &str| Some(json!({ "dir": dir, "passphrase": pass }));
    let dir = list[0]["dir"].as_str().unwrap().to_string();
    for (d, p, code) in [("/volume1/backup", pass.as_str(), "move-package-invalid"), (dir.as_str(), "short", "move-passphrase-invalid")] {
        let refused = c.call("POST", "/api/v1/move/inspect", inspect(d, p)).await.unwrap();
        assert_eq!((refused.status, refused.body["code"].as_str()), (400, Some(code)));
    }
    let job = c.call("POST", "/api/v1/move/inspect", inspect(&dir, &pass)).await.unwrap();
    assert_eq!(job.status, 200, "{job:?}");
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(done["kind"], "move-inspect");
    conforms("MoveInspection", &done["result"]);
    let checks: Vec<(&str, &str)> =
        done["result"]["checks"].as_array().unwrap().iter().map(|c| (c["key"].as_str().unwrap(), c["state"].as_str().unwrap())).collect();
    for expected in
        [("move-check-php", "ok"), ("move-check-web-station", "ok"), ("move-check-apache", "ok"), ("move-check-data-folder", "info")]
    {
        assert!(checks.contains(&expected), "{expected:?} in {checks:?}");
    }
    assert!(!done.to_string().contains(&pass));
    let wrong = c.call("POST", "/api/v1/move/inspect", inspect(&dir, "wrong passphrase of some length")).await.unwrap();
    let failed = wait_job(&c, wrong.body["id"].as_str().unwrap()).await;
    assert_eq!((failed["state"].as_str(), failed["error"]["code"].as_str()), (Some("failed"), Some("move-passphrase")), "{failed}");
    for entry in std::fs::read_dir(mock.app.paths.jobs()).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(!text.contains(&pass), "passphrase stored in a job");
    }

    // A resumed job has no passphrase and does not write a package.
    let resumed = c.call("POST", &format!("/api/v1/jobs/{}/resume", done["id"].as_str().unwrap()), None).await.unwrap();
    if resumed.status == 200 {
        let again = wait_job(&c, done["id"].as_str().unwrap()).await;
        assert_ne!(again["state"], "done", "{again}");
    }

    let name = list[0]["name"].as_str().unwrap();
    let gone = c.call("DELETE", &format!("{path}/{name}"), None).await.unwrap();
    assert_eq!(gone.status, 200, "{gone:?}");
    assert!(c.call("GET", &path, None).await.unwrap().body.as_array().unwrap().is_empty());
    assert_eq!(c.call("DELETE", &format!("{path}/{name}"), None).await.unwrap().status, 404);
    assert!(mock.nas.lock().unwrap().move_packages.is_empty());
}

/// The new NAS pairs with the old one like a device, makes a package there
/// with the old NAS's own password confirmation, and copies it in pieces.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_nas_fetches_a_package_from_the_old_one() {
    let old = start(Options::default()).await;
    let new = start(Options { http_sources: true, ..Options::default() }).await;
    old.app.store.write(|s| s.settings.remote_access = true);
    new.app.store.write(|s| s.settings.remote_access = true);
    let o = admin(&old.base()).await;
    let n = admin(&new.base()).await;
    let job = o.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&o, job.body["id"].as_str().unwrap()).await["state"], "done");
    let inst = o.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();

    // The old NAS makes a pairing code (its own window, its own password).
    assert_eq!(o.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let offer = o.call("POST", "/api/v1/devices/pairing", None).await.unwrap();
    assert_eq!(offer.status, 200, "{offer:?}");
    let code = offer.body["code"].as_str().unwrap();
    let pairing = json!({ "v": 1, "url": format!("{}{}", old.base(), ncm_core::pairing::GATEWAY), "pin": "", "code": code }).to_string();

    // The new NAS pairs; that needs its own password confirmation.
    let refused = n.call("POST", "/api/v1/move/sources", Some(json!({ "pairing": pairing }))).await.unwrap();
    assert_eq!(refused.status, 403);
    assert_eq!(n.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let bad = n.call("POST", "/api/v1/move/sources", Some(json!({ "pairing": "{\"v\":1}" }))).await.unwrap();
    assert_eq!((bad.status, bad.body["code"].as_str()), (400, Some("move-source-code")));
    let source = n.call("POST", "/api/v1/move/sources", Some(json!({ "pairing": pairing }))).await.unwrap();
    assert_eq!(source.status, 200, "{source:?}");
    conforms("MoveSource", &source.body);
    let sid = source.body["id"].as_str().unwrap().to_string();
    // The pairing of a move lasts seven days at most, on both sides.
    let now = ncm_core::now();
    assert!(source.body["expires_at"].as_u64().unwrap() <= now + 7 * 86400 + 60);
    let devices = o.call("GET", "/api/v1/devices", None).await.unwrap().body;
    assert_eq!(devices.as_array().unwrap().len(), 1);
    assert!(devices[0]["expires_at"].as_u64().unwrap() <= now + 7 * 86400 + 60);
    // The code is used up.
    let again = n.call("POST", "/api/v1/move/sources", Some(json!({ "pairing": pairing }))).await.unwrap();
    assert_ne!(again.status, 200);
    let list = n.call("GET", "/api/v1/move/sources", None).await.unwrap().body;
    conforms_list("MoveSource", &list);
    assert_eq!(list.as_array().unwrap().len(), 1);

    // What the old NAS has, read through the pairing.
    let instances = n.call("GET", &format!("/api/v1/move/sources/{sid}/instances"), None).await.unwrap();
    assert_eq!(instances.status, 200, "{instances:?}");
    assert_eq!(instances.body[0]["id"].as_str(), Some(inst.as_str()));
    let path = format!("/api/v1/move/sources/{sid}/instances/{inst}/move-packages");
    assert!(n.call("GET", &path, None).await.unwrap().body.as_array().unwrap().is_empty());

    // A package on the old NAS needs the old NAS's password, passed through.
    let pass = ncm_core::movepkg::passphrase_from(&[7; 30]);
    let export = json!({ "target_dir": "/volume1/backup", "passphrase": pass });
    let refused = n.call("POST", &path, Some(export.clone())).await.unwrap();
    assert_eq!((refused.status, refused.body["code"].as_str()), (403, Some("move-source-step-up-required")), "{refused:?}");
    let wrong = n.call("POST", &format!("/api/v1/move/sources/{sid}/step-up"), Some(json!({ "password": "wrong" }))).await.unwrap();
    assert_ne!(wrong.status, 200);
    let up = n.call("POST", &format!("/api/v1/move/sources/{sid}/step-up"), Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    assert_eq!(up.status, 200, "{up:?}");
    let remote_job = n.call("POST", &path, Some(export)).await.unwrap();
    assert_eq!(remote_job.status, 200, "{remote_job:?}");
    let rid = remote_job.body["id"].as_str().unwrap().to_string();
    let mut state = String::new();
    for _ in 0..100 {
        let j = n.call("GET", &format!("/api/v1/move/sources/{sid}/jobs/{rid}"), None).await.unwrap().body;
        state = j["state"].as_str().unwrap_or_default().to_string();
        if state == "done" || state == "failed" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(state, "done");
    let packages = n.call("GET", &path, None).await.unwrap().body;
    let name = packages[0]["name"].as_str().unwrap().to_string();

    // Copy it to this NAS: pieces of up to 4 MiB, written in pieces of 2 MiB.
    let fetch = json!({ "instance": inst, "name": name, "target_dir": "/volume2/move" });
    let bad = n
        .call(
            "POST",
            &format!("/api/v1/move/sources/{sid}/fetch"),
            Some(json!({ "instance": inst, "name": "../x", "target_dir": "/volume2/move" })),
        )
        .await
        .unwrap();
    assert_eq!(bad.status, 400);
    let job = n.call("POST", &format!("/api/v1/move/sources/{sid}/fetch"), Some(fetch)).await.unwrap();
    assert_eq!(job.status, 200, "{job:?}");
    let done = wait_job(&n, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    let dir = format!("/volume2/move/{name}");
    assert_eq!(done["result"]["dir"].as_str(), Some(dir.as_str()));
    let source_files = old.nas.lock().unwrap().package_files.values().next().cloned().unwrap();
    let copied = new.nas.lock().unwrap().package_files.get(&dir).cloned().unwrap();
    assert_eq!(copied, source_files, "the copy is the same, byte for byte");
    let writes =
        new.nas.lock().unwrap().requests.iter().filter(|r| matches!(r, ncm_core::protocol::Request::MovePackageWrite { .. })).count();
    assert!(writes >= 7, "the big part went in pieces: {writes}");
    for r in new.nas.lock().unwrap().requests.iter() {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
    }
    let received = n.call("GET", "/api/v1/move/received", None).await.unwrap().body;
    conforms_list("MovePackage", &received);
    assert_eq!((received[0]["dir"].as_str(), received[0]["complete"].as_bool()), (Some(dir.as_str()), Some(true)));
    // The passphrase stays out of this NAS's jobs and state.
    for entry in std::fs::read_dir(new.app.paths.jobs()).unwrap() {
        assert!(!std::fs::read_to_string(entry.unwrap().path()).unwrap().contains(&pass));
    }
    assert!(!std::fs::read_to_string(new.app.paths.state()).unwrap().contains(&pass));

    // Forgetting the old NAS revokes the pairing there, without its password:
    // a second pairing that never confirmed a password goes at once.
    let offer = o.call("POST", "/api/v1/devices/pairing", None).await.unwrap();
    let second = json!({ "v": 1, "url": format!("{}{}", old.base(), ncm_core::pairing::GATEWAY), "pin": "", "code": offer.body["code"] })
        .to_string();
    let added = n.call("POST", "/api/v1/move/sources", Some(json!({ "pairing": second }))).await.unwrap();
    assert_eq!(added.status, 200, "{added:?}");
    assert_eq!(o.call("GET", "/api/v1/devices", None).await.unwrap().body.as_array().unwrap().len(), 2);
    let gone = n.call("DELETE", &format!("/api/v1/move/sources/{}", added.body["id"].as_str().unwrap()), None).await.unwrap();
    assert_eq!((gone.status, gone.body["revoked"].as_bool()), (200, Some(true)), "{gone:?}");
    assert_eq!(o.call("GET", "/api/v1/devices", None).await.unwrap().body.as_array().unwrap().len(), 1);
    let gone = n.call("DELETE", &format!("/api/v1/move/sources/{sid}"), None).await.unwrap();
    assert_eq!((gone.status, gone.body["revoked"].as_bool()), (200, Some(true)), "{gone:?}");
    assert!(n.call("GET", "/api/v1/move/sources", None).await.unwrap().body.as_array().unwrap().is_empty());
    assert!(o.call("GET", "/api/v1/devices", None).await.unwrap().body.as_array().unwrap().is_empty());
    assert!(!new.app.paths.var.join("move-sources").join(format!("{sid}.key")).exists());
    let audit = n.call("GET", "/api/v1/audit", None).await.unwrap().body.to_string();
    for action in ["move-source-add", "move-source-step-up", "move-source-export", "move-fetch", "move-source-remove"] {
        assert!(audit.contains(action), "{action}");
    }
    assert!(!audit.contains(ADMIN_PASSWORD));
}

/// A trial import sets the installation up part by part, leaves it in
/// maintenance mode without a background task and adopts it; running it
/// again is allowed.
#[tokio::test(flavor = "multi_thread")]
async fn a_trial_import_sets_the_installation_up() {
    use ncm_core::protocol::{MoveImportPart as Part, Request};
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let pass = ncm_core::movepkg::passphrase_from(&[9; 30]);
    let made = c
        .call(
            "POST",
            &format!("/api/v1/instances/{id}/move-packages"),
            Some(json!({ "target_dir": "/volume1/backup", "passphrase": pass })),
        )
        .await
        .unwrap();
    let done = wait_job(&c, made.body["id"].as_str().unwrap()).await;
    let dir = done["result"]["dir"].as_str().unwrap().to_string();

    let body = Some(json!({ "dir": dir, "passphrase": pass }));
    let job = c.call("POST", "/api/v1/move/import", body.clone()).await.unwrap();
    assert_eq!(job.status, 200, "{job:?}");
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(done["kind"], "move-import");
    assert_eq!((done["result"]["final"].as_bool(), done["result"]["data_matches"].as_bool()), (Some(false), Some(true)));
    let parts = mock.nas.lock().unwrap().imported.clone();
    assert_eq!(
        parts,
        [
            Part::DataCheck,
            Part::Secrets,
            Part::Project,
            Part::PhpProfile,
            Part::PhpCli,
            Part::Blocks,
            Part::Program,
            Part::Config,
            Part::Database,
            Part::Leftovers
        ]
    );
    let requests = mock.nas.lock().unwrap().requests.clone();
    for r in &requests {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
    }
    // A trial stays in maintenance mode and gets no background task.
    let occ: Vec<Vec<String>> =
        requests.iter().filter_map(|r| if let Request::Occ { args, .. } = r { Some(args.clone()) } else { None }).collect();
    assert!(occ.iter().any(|a| a == &["maintenance:mode", "--on"]), "{occ:?}");
    assert!(!requests.iter().any(|r| matches!(r, Request::CronTask { .. })));
    // The installation is known and adopted with the package's target.
    let list = c.call("GET", "/api/v1/instances", None).await.unwrap().body;
    let moved = list.as_array().unwrap().iter().find(|i| i["path"] == "/volume1/web/moved").expect("imported installation");
    assert_eq!(moved["adopted"], true);
    for entry in std::fs::read_dir(mock.app.paths.jobs()).unwrap() {
        assert!(!std::fs::read_to_string(entry.unwrap().path()).unwrap().contains(&pass));
    }
    // Checking a package again after the trial finds no problem: the app
    // offers the import (and so the final state) only then.
    let again = c.call("POST", "/api/v1/move/inspect", body.clone()).await.unwrap();
    let report = wait_job(&c, again.body["id"].as_str().unwrap()).await;
    let problems: Vec<&serde_json::Value> =
        report["result"]["checks"].as_array().unwrap().iter().filter(|c| c["state"] == "critical").collect();
    assert!(problems.is_empty(), "{problems:?}");
    // Again: allowed, the earlier import is not "another installation".
    let again = c.call("POST", "/api/v1/move/import", body).await.unwrap();
    assert_eq!(wait_job(&c, again.body["id"].as_str().unwrap()).await["state"], "done");
}

/// Importing needs the password; a trial with a data folder that differs
/// from the package only warns (the data is still being copied).
#[tokio::test(flavor = "multi_thread")]
async fn a_trial_import_warns_on_different_data() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    let pass = ncm_core::movepkg::passphrase_from(&[3; 30]);
    let refused =
        c.call("POST", "/api/v1/move/import", Some(json!({ "dir": "/volume1/backup/ncm-move-1", "passphrase": pass }))).await.unwrap();
    assert_eq!((refused.status, refused.body["code"].as_str()), (403, Some("step-up-required")));
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let made = c
        .call(
            "POST",
            &format!("/api/v1/instances/{id}/move-packages"),
            Some(json!({ "target_dir": "/volume1/backup", "passphrase": pass })),
        )
        .await
        .unwrap();
    let made = wait_job(&c, made.body["id"].as_str().unwrap()).await;
    let dir = made["result"]["dir"].as_str().unwrap_or_else(|| panic!("{made}")).to_string();
    // The mock's packages are trials; a different data folder only warns there.
    mock.nas.lock().unwrap().data_differs = true;
    let job = c.call("POST", "/api/v1/move/import", Some(json!({ "dir": dir, "passphrase": pass }))).await.unwrap();
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!((done["state"].as_str(), done["result"]["data_matches"].as_bool()), (Some("done"), Some(false)), "{done}");
    let data_step = done["steps"].as_array().unwrap().iter().find(|s| s["key"] == "step-move-data").unwrap().clone();
    assert_eq!(data_step["state"], "skipped");
}

/// The final state: maintenance mode and the tasks stop on the old NAS, the
/// installation counts as moved (no changes there until it is brought
/// back), and its import needs the same data and goes online.
#[tokio::test(flavor = "multi_thread")]
async fn the_final_state_moves_the_installation() {
    use ncm_core::protocol::Request;
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let pass = ncm_core::movepkg::passphrase_from(&[5; 30]);
    let body = json!({ "target_dir": "/volume1/backup", "passphrase": pass, "final_state": true });
    let made = c.call("POST", &format!("/api/v1/instances/{id}/move-packages"), Some(body.clone())).await.unwrap();
    assert_eq!(made.status, 200, "{made:?}");
    let done = wait_job(&c, made.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    let dir = done["result"]["dir"].as_str().unwrap().to_string();
    let export = mock
        .nas
        .lock()
        .unwrap()
        .requests
        .iter()
        .rev()
        .find_map(|r| if let Request::MoveExport { kind, .. } = r { Some(*kind) } else { None });
    assert_eq!(export, Some(ncm_core::movepkg::PackageKind::Final));

    // Moved: shown, and no change, update or second final state here.
    let summary = c.call("GET", "/api/v1/instances", None).await.unwrap().body;
    let me = summary.as_array().unwrap().iter().find(|i| i["id"] == id.as_str()).unwrap().clone();
    conforms("InstanceSummary", &me);
    assert!(me["moved_at"].as_u64().is_some(), "{me}");
    let again = c.call("POST", &format!("/api/v1/instances/{id}/move-packages"), Some(body)).await.unwrap();
    assert_eq!((again.status, again.body["code"].as_str()), (409, Some("move-instance-moved")));
    let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({ "findings": [] }))).await.unwrap();
    let applied = c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({ "plan": plan.body["id"] }))).await.unwrap();
    assert_eq!((applied.status, applied.body["code"].as_str()), (409, Some("move-instance-moved")), "{applied:?}");
    let update = c
        .call("POST", &format!("/api/v1/instances/{id}/update"), Some(json!({ "target_major": null, "backup_database": true })))
        .await
        .unwrap();
    assert_eq!(update.status, 409);
    let audit = c.call("GET", "/api/v1/audit", None).await.unwrap().body.to_string();
    assert!(audit.contains("move-export-final"));

    // The final import needs the same data, then goes online with its task.
    mock.nas.lock().unwrap().data_differs = true;
    let job = c.call("POST", "/api/v1/move/import", Some(json!({ "dir": dir, "passphrase": pass }))).await.unwrap();
    let failed = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!((failed["state"].as_str(), failed["error"]["code"].as_str()), (Some("failed"), Some("move-data-differs")), "{failed}");
    mock.nas.lock().unwrap().data_differs = false;
    let job = c.call("POST", "/api/v1/move/import", Some(json!({ "dir": dir, "passphrase": pass }))).await.unwrap();
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!((done["state"].as_str(), done["result"]["final"].as_bool()), (Some("done"), Some(true)), "{done}");
    let requests = mock.nas.lock().unwrap().requests.clone();
    let occ: Vec<Vec<String>> =
        requests.iter().filter_map(|r| if let Request::Occ { args, .. } = r { Some(args.clone()) } else { None }).collect();
    assert!(occ.iter().any(|a| a == &["maintenance:mode", "--off"]), "{occ:?}");
    assert!(requests.iter().any(|r| matches!(r, Request::CronTask { .. })));

    // The way back on the old NAS: needs the password, then changes are allowed again.
    let back = c.call("POST", &format!("/api/v1/instances/{id}/move-back"), None).await.unwrap();
    assert_eq!(back.status, 200, "{back:?}");
    let summary = c.call("GET", "/api/v1/instances", None).await.unwrap().body;
    let me = summary.as_array().unwrap().iter().find(|i| i["id"] == id.as_str()).unwrap().clone();
    assert!(me.get("moved_at").is_none() || me["moved_at"].is_null(), "{me}");
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/move-back"), None).await.unwrap().status, 409);
}

/// Database and Redis in a Compose project of the user's own: the import
/// names it, starts no compose file and leaves its folders alone.
#[tokio::test(flavor = "multi_thread")]
async fn own_containers_are_left_to_the_user() {
    use ncm_core::protocol::{MoveImportPart as Part, Request};
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    mock.nas.lock().unwrap().foreign_project = true;
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let pass = ncm_core::movepkg::passphrase_from(&[6; 30]);
    let made = c
        .call(
            "POST",
            &format!("/api/v1/instances/{id}/move-packages"),
            Some(json!({ "target_dir": "/volume1/backup", "passphrase": pass })),
        )
        .await
        .unwrap();
    let dir = wait_job(&c, made.body["id"].as_str().unwrap()).await["result"]["dir"].as_str().unwrap().to_string();
    let inspect = c.call("POST", "/api/v1/move/inspect", Some(json!({ "dir": dir, "passphrase": pass }))).await.unwrap();
    let report = wait_job(&c, inspect.body["id"].as_str().unwrap()).await;
    let checks: Vec<(&str, &str)> =
        report["result"]["checks"].as_array().unwrap().iter().map(|c| (c["key"].as_str().unwrap(), c["state"].as_str().unwrap())).collect();
    assert!(checks.contains(&("move-check-own-containers", "warning")), "{checks:?}");
    let before = mock.nas.lock().unwrap().requests.len();
    let job = c.call("POST", "/api/v1/move/import", Some(json!({ "dir": dir, "passphrase": pass }))).await.unwrap();
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    let requests = mock.nas.lock().unwrap().requests[before..].to_vec();
    assert!(!requests.iter().any(|r| matches!(r, Request::Compose { .. } | Request::EnsureFolder { .. })), "{requests:?}");
    assert!(!mock.nas.lock().unwrap().imported.contains(&Part::Project));
    assert!(mock.nas.lock().unwrap().imported.contains(&Part::Database));
}

/// nginx with the Redis package: the package must be here; the service is an
/// nginx one and has the manager's rules before its portal goes online.
#[tokio::test(flavor = "multi_thread")]
async fn an_nginx_package_gets_its_rules_first() {
    use ncm_core::protocol::{ManagedFile, Request, WebStation};
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    {
        let mut nas = mock.nas.lock().unwrap();
        nas.nginx_package = true;
        nas.observed.web_service.as_mut().unwrap().backend = "nginx".into();
        nas.observed.nginx_user_conf_managed = true;
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let pass = ncm_core::movepkg::passphrase_from(&[4; 30]);
    let made = c
        .call(
            "POST",
            &format!("/api/v1/instances/{id}/move-packages"),
            Some(json!({ "target_dir": "/volume1/backup", "passphrase": pass })),
        )
        .await
        .unwrap();
    let dir = wait_job(&c, made.body["id"].as_str().unwrap()).await["result"]["dir"].as_str().unwrap().to_string();
    let body = Some(json!({ "dir": dir, "passphrase": pass }));
    // Rules the manager wrote are not the user's own in the package.
    let exported = mock
        .nas
        .lock()
        .unwrap()
        .requests
        .iter()
        .find_map(|r| if let Request::MoveExport { profile, .. } = r { profile.clone() } else { None })
        .expect("target in the package");
    assert_eq!((exported.runtime.web_server, exported.kept.leave_web_conf), (ncm_api::WebServer::Nginx, false));
    // Without the Redis package the import does not start.
    let job = c.call("POST", "/api/v1/move/import", body.clone()).await.unwrap();
    let failed = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(failed["error"]["code"], "move-not-ready", "{failed}");
    assert!(failed.to_string().contains("move-check-redis-package"), "{failed}");
    let before = {
        let mut nas = mock.nas.lock().unwrap();
        nas.facts.redis_package = true;
        nas.requests.len()
    };
    let job = c.call("POST", "/api/v1/move/import", body).await.unwrap();
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    let requests = mock.nas.lock().unwrap().requests[before..].to_vec();
    let rules = requests
        .iter()
        .position(|r| matches!(r, Request::WriteFile { file: ManagedFile::NginxUserConf { .. }, content, .. } if content.contains("/run/php-fpm/php-2fe24e96-58dc-418d-a3ee-844c0b944456.sock")))
        .expect("nginx rules");
    for r in &requests {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
        if let Request::WebStation { call: WebStation::CreateService { backend, .. }, .. } = r {
            assert_eq!(*backend, 0);
        }
    }
    if let Some(portal) = requests.iter().position(|r| matches!(r, Request::WebStation { call: WebStation::CreatePortal { .. }, .. })) {
        assert!(rules < portal, "rules come before the portal");
    }
}

/// The database in the MariaDB 10 package: the package must be here, and the
/// password of its `root` reaches only the database step and no file.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_password_is_used_once_and_never_stored() {
    use ncm_core::protocol::{MoveImportPart as Part, Request};
    const ROOT: &str = "root-of-mariadb-10-Xy7";
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    mock.nas.lock().unwrap().mariadb10_package = true;
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let pass = ncm_core::movepkg::passphrase_from(&[2; 30]);
    let made = c
        .call(
            "POST",
            &format!("/api/v1/instances/{id}/move-packages"),
            Some(json!({ "target_dir": "/volume1/backup", "passphrase": pass })),
        )
        .await
        .unwrap();
    let dir = wait_job(&c, made.body["id"].as_str().unwrap()).await["result"]["dir"].as_str().unwrap().to_string();
    let bad = json!({ "dir": dir, "passphrase": pass, "database_root_password": "two\nlines" });
    assert_eq!(c.call("POST", "/api/v1/move/import", Some(bad)).await.unwrap().status, 400);
    let body = Some(json!({ "dir": dir, "passphrase": pass, "database_root_password": ROOT }));
    let job = c.call("POST", "/api/v1/move/import", body.clone()).await.unwrap();
    let failed = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(failed["error"]["code"], "move-not-ready", "{failed}");
    mock.nas.lock().unwrap().facts.mariadb10_package = true;
    let job = c.call("POST", "/api/v1/move/import", body).await.unwrap();
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    let requests = mock.nas.lock().unwrap().requests.clone();
    let mut given = 0;
    for r in &requests {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}"));
        if let Request::MoveImport { part, database_root_password, .. } = r {
            assert_eq!(database_root_password == ROOT, *part == Part::Database, "{part:?}");
            given += usize::from(*part == Part::Database);
        }
    }
    assert_eq!(given, 1);
    assert!(!done.to_string().contains(ROOT));
    assert!(!c.call("GET", "/api/v1/audit", None).await.unwrap().body.to_string().contains(ROOT));
    for entry in std::fs::read_dir(mock.app.paths.jobs()).unwrap() {
        assert!(!std::fs::read_to_string(entry.unwrap().path()).unwrap().contains(ROOT));
    }
    assert!(!std::fs::read_to_string(mock.app.paths.state()).unwrap_or_default().contains(ROOT));
}

/// A container installation: database and Redis first, the app only when its
/// program and database are there; a trial stays in maintenance mode.
#[tokio::test(flavor = "multi_thread")]
async fn containers_start_the_app_last() {
    use ncm_core::protocol::{ComposeAction, MoveImportPart as Part, Request, WebStation};
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    {
        let mut nas = mock.nas.lock().unwrap();
        nas.docker_package = true;
        // None of these is needed for containers.
        nas.facts.apache24 = false;
        nas.facts.web_station = false;
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let pass = ncm_core::movepkg::passphrase_from(&[11; 30]);
    let made = c
        .call(
            "POST",
            &format!("/api/v1/instances/{id}/move-packages"),
            Some(json!({ "target_dir": "/volume1/backup", "passphrase": pass })),
        )
        .await
        .unwrap();
    let dir = wait_job(&c, made.body["id"].as_str().unwrap()).await["result"]["dir"].as_str().unwrap().to_string();
    let before = mock.nas.lock().unwrap().requests.len();
    let map = json!({ "/volume1/docker/moved": "/volume1/docker/cloud" });
    let body = Some(json!({ "dir": dir, "passphrase": pass, "path_map": map }));
    let job = c.call("POST", "/api/v1/move/import", body.clone()).await.unwrap();
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    let requests = mock.nas.lock().unwrap().requests[before..].to_vec();
    for r in &requests {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
    }
    let at = |what: &str, f: &dyn Fn(&Request) -> bool| requests.iter().position(f).unwrap_or_else(|| panic!("{what} missing"));
    let compose = |a: ComposeAction| move |r: &Request| matches!(r, Request::Compose { action, project } if *action == a && project == "/volume1/docker/cloud");
    let part = |p: Part| move |r: &Request| matches!(r, Request::MoveImport { part, .. } if *part == p);
    let order = [
        at("project", &part(Part::Project)),
        at("down", &compose(ComposeAction::Down)),
        at("image", &part(Part::AppImage)),
        at("program", &part(Part::Program)),
        at("config", &part(Part::Config)),
        at("services", &compose(ComposeAction::UpServices)),
        at("database", &part(Part::Database)),
        at("app", &compose(ComposeAction::Up)),
        at("maintenance", &|r| matches!(r, Request::Occ { args, .. } if args == &["maintenance:mode", "--on"])),
        at("proxy", &|r| matches!(r, Request::WebStation { call: WebStation::ReverseProxy { port: 18080, .. }, .. })),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    // Nothing of a Web Station installation, and no background jobs yet.
    assert!(!requests.iter().any(|r| matches!(
        r,
        Request::WebStation { call: WebStation::CreateService { .. } | WebStation::PhpProfile { .. }, .. } | Request::CronTask { .. }
    )));
    assert!(!requests.iter().any(|r| part(Part::PhpProfile)(r) || part(Part::PhpCli)(r)));
    let rec = mock.app.store.read(|s| s.instances.values().find(|r| r.path == "/volume1/docker/cloud").cloned()).expect("imported");
    assert_eq!((rec.kind, rec.container.as_str(), rec.adopted), (ncm_api::InstanceKind::Docker, "cloud-app", true));
    // A newer package may replace the trial.
    let again = c.call("POST", "/api/v1/move/import", body).await.unwrap();
    assert_eq!(wait_job(&c, again.body["id"].as_str().unwrap()).await["state"], "done");
}

/// The regular configuration backup: set with the password, made for a
/// public key the manager cannot open, and only its own surplus goes.
#[tokio::test(flavor = "multi_thread")]
async fn regular_backups_use_a_public_key_and_keep_the_newest() {
    use ncm_core::protocol::Request;
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    let url = format!("/api/v1/instances/{id}/backup-plan");
    let none = c.call("GET", &url, None).await.unwrap();
    conforms("BackupPlanState", &none.body);
    assert!(none.body["plan"].is_null());
    let key = c.call("POST", "/api/v1/move/key", None).await.unwrap().body;
    conforms("MoveKey", &key);
    let secret = key["secret_key"].as_str().unwrap().to_string();
    let plan = json!({
        "enabled": true, "target_dir": "/volume1/backup/", "recipient": key["recipient"], "every_days": 7, "hour": 3, "keep": 2,
    });
    let refused = c.call("PUT", &url, Some(plan.clone())).await.unwrap();
    assert_eq!((refused.status, refused.body["code"].as_str()), (403, Some("step-up-required")));
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let missing = c.call("POST", &format!("{url}/run"), None).await.unwrap();
    assert_eq!((missing.status, missing.body["code"].as_str()), (404, Some("backup-plan-missing")));
    // A secret key or a key with a typing error is no public key.
    let good = key["recipient"].as_str().unwrap();
    let typo = format!("{}{}", &good[..good.len() - 1], if good.ends_with('q') { "p" } else { "q" });
    for bad in [secret.clone(), typo] {
        let mut p = plan.clone();
        p["recipient"] = json!(bad);
        let r = c.call("PUT", &url, Some(p)).await.unwrap();
        assert_eq!((r.status, r.body["code"].as_str()), (400, Some("backup-key-invalid")), "{r:?}");
    }
    let set = c.call("PUT", &url, Some(plan.clone())).await.unwrap();
    assert_eq!(set.status, 200, "{set:?}");
    conforms("BackupPlanState", &set.body);
    assert_eq!(set.body["plan"]["target_dir"], "/volume1/backup");

    // A package made by hand is never counted or removed.
    let pass = ncm_core::movepkg::passphrase_from(&[12; 30]);
    let made = c
        .call(
            "POST",
            &format!("/api/v1/instances/{id}/move-packages"),
            Some(json!({ "target_dir": "/volume1/backup", "passphrase": pass })),
        )
        .await
        .unwrap();
    let by_hand = wait_job(&c, made.body["id"].as_str().unwrap()).await["result"]["name"].as_str().unwrap().to_string();
    let mut names = Vec::new();
    for _ in 0..3 {
        let job = c.call("POST", &format!("{url}/run"), None).await.unwrap();
        assert_eq!(job.status, 200, "{job:?}");
        let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
        assert_eq!((done["state"].as_str(), done["kind"].as_str()), (Some("done"), Some("config-backup")), "{done}");
        names.push(done["result"]["name"].as_str().unwrap().to_string());
    }
    let list = c.call("GET", &format!("/api/v1/instances/{id}/move-packages"), None).await.unwrap().body;
    conforms_list("MovePackage", &list);
    let mut left: Vec<(String, bool)> =
        list.as_array().unwrap().iter().map(|p| (p["name"].as_str().unwrap().to_string(), p["scheduled"].as_bool().unwrap())).collect();
    left.sort();
    assert_eq!(left, [(by_hand, false), (names[1].clone(), true), (names[2].clone(), true)]);
    let requests = mock.nas.lock().unwrap().requests.clone();
    let exports: Vec<(String, String)> = requests
        .iter()
        .filter_map(|r| {
            ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}"));
            if let Request::MoveExport { passphrase, recipient, .. } = r { Some((passphrase.clone(), recipient.clone())) } else { None }
        })
        .collect();
    assert_eq!(exports.len(), 4);
    assert!(exports[1..].iter().all(|(p, r)| p.is_empty() && r == key["recipient"].as_str().unwrap()));
    // The secret key is nowhere on the NAS.
    assert!(!std::fs::read_to_string(mock.app.paths.state()).unwrap_or_default().contains(&secret));
    assert!(!c.call("GET", "/api/v1/audit", None).await.unwrap().body.to_string().contains(&secret));
    let state = c.call("GET", &url, None).await.unwrap().body;
    let last = state["last_at"].as_u64().expect("last backup");
    assert!(state["last_error"].is_null());
    // Not due right after; due a week later at its hour; not once moved.
    assert!(ncm_agent::engine::due_backups(&mock.app, last + 3600, 3).is_empty());
    assert_eq!(ncm_agent::engine::due_backups(&mock.app, last + 7 * 86400, 3), std::slice::from_ref(&id));
    mock.app.store.write(|s| s.instances.get_mut(&id).unwrap().moved_at = Some(1));
    assert!(ncm_agent::engine::due_backups(&mock.app, last + 7 * 86400, 3).is_empty());
    mock.app.store.write(|s| s.instances.get_mut(&id).unwrap().moved_at = None);
    assert_eq!(c.call("DELETE", &url, None).await.unwrap().status, 200);
    assert!(c.call("GET", &url, None).await.unwrap().body["plan"].is_null());
}

/// A trial can be discarded: with the password, only while it is one, and
/// the installation is forgotten; afterwards it can be imported again.
#[tokio::test(flavor = "multi_thread")]
async fn a_trial_can_be_discarded() {
    use ncm_core::protocol::Request;
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let source = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0].clone();
    conforms("InstanceSummary", &source);
    assert_eq!(source["trial"], false);
    let source = source["id"].as_str().unwrap().to_string();
    let no = c.call("POST", &format!("/api/v1/instances/{source}/move-discard"), None).await.unwrap();
    assert_eq!((no.status, no.body["code"].as_str()), (403, Some("step-up-required")));
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    // An installation no trial made is never removed.
    let no = c.call("POST", &format!("/api/v1/instances/{source}/move-discard"), None).await.unwrap();
    assert_eq!((no.status, no.body["code"].as_str()), (409, Some("move-not-trial")));
    let pass = ncm_core::movepkg::passphrase_from(&[13; 30]);
    let package = |final_state: bool| json!({ "target_dir": "/volume1/backup", "passphrase": pass, "final_state": final_state });
    let exports = format!("/api/v1/instances/{source}/move-packages");
    let made = c.call("POST", &exports, Some(package(false))).await.unwrap();
    let dir = wait_job(&c, made.body["id"].as_str().unwrap()).await["result"]["dir"].as_str().unwrap().to_string();
    let import = Some(json!({ "dir": dir, "passphrase": pass }));
    let find = |list: &Value| list.as_array().unwrap().iter().find(|i| i["path"] == "/volume1/web/moved").cloned();
    for _ in 0..2 {
        let job = c.call("POST", "/api/v1/move/import", import.clone()).await.unwrap();
        assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
        let trial = find(&c.call("GET", "/api/v1/instances", None).await.unwrap().body).expect("imported");
        assert_eq!(trial["trial"], true);
        let url = format!("/api/v1/instances/{}", trial["id"].as_str().unwrap());
        assert_eq!(c.call("GET", &url, None).await.unwrap().body["summary"]["trial"], true);
        let job = c.call("POST", &format!("{url}/move-discard"), None).await.unwrap();
        assert_eq!(job.status, 200, "{job:?}");
        let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
        assert_eq!((done["state"].as_str(), done["kind"].as_str()), (Some("done"), Some("move-discard")), "{done}");
        assert!(find(&c.call("GET", "/api/v1/instances", None).await.unwrap().body).is_none());
        assert_eq!(c.call("POST", &format!("{url}/move-discard"), None).await.unwrap().status, 404);
    }
    let requests = mock.nas.lock().unwrap().requests.clone();
    let discarded: Vec<&str> = requests
        .iter()
        .filter_map(|r| if let Request::MoveDiscard { instance } = r { Some(instance.path.as_str()) } else { None })
        .collect();
    assert_eq!(discarded, ["/volume1/web/moved", "/volume1/web/moved"]);
    assert!(c.call("GET", "/api/v1/audit", None).await.unwrap().body.to_string().contains("move-discard"));

    // The final state is no trial any more.
    let made = c.call("POST", &exports, Some(package(true))).await.unwrap();
    let dir = wait_job(&c, made.body["id"].as_str().unwrap()).await["result"]["dir"].as_str().unwrap().to_string();
    let job = c.call("POST", "/api/v1/move/import", Some(json!({ "dir": dir, "passphrase": pass }))).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let live = find(&c.call("GET", "/api/v1/instances", None).await.unwrap().body).expect("imported");
    assert_eq!(live["trial"], false);
    let no = c.call("POST", &format!("/api/v1/instances/{}/move-discard", live["id"].as_str().unwrap()), None).await.unwrap();
    assert_eq!((no.status, no.body["code"].as_str()), (409, Some("move-not-trial")));
}

/// A failed regular backup is told once, not at every new try; after a good
/// one the next failure is told again.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_backup_is_told_once() {
    use ncm_core::protocol::Request;
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let url = format!("/api/v1/instances/{id}/backup-plan");
    let key = c.call("POST", "/api/v1/move/key", None).await.unwrap().body;
    let plan = json!({
        "enabled": true, "target_dir": "/volume1/backup", "recipient": key["recipient"], "every_days": 7, "hour": 3, "keep": 2,
    });
    assert_eq!(c.call("PUT", &url, Some(plan)).await.unwrap().status, 200);
    let told = || mock.nas.lock().unwrap().requests.iter().filter(|r| matches!(r, Request::NotifyBackupFailed { .. })).count();
    for (fails, expected) in [(true, 1), (true, 1), (false, 1), (true, 2)] {
        mock.nas.lock().unwrap().export_fails = fails;
        let job = c.call("POST", &format!("{url}/run"), None).await.unwrap();
        let end = wait_job(&c, job.body["id"].as_str().unwrap()).await;
        assert_eq!(end["state"], if fails { "failed" } else { "done" }, "{end}");
        assert_eq!(told(), expected, "after a run that {}", if fails { "failed" } else { "worked" });
    }
    for r in &mock.nas.lock().unwrap().requests {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
    }
}

/// The regular check is a thorough one exactly when DSM, the PHP package or
/// Nextcloud changed since the last thorough check that worked, and a new
/// problem is told once, by name and number only.
#[tokio::test(flavor = "multi_thread")]
async fn updates_bring_a_thorough_check_and_new_problems_one_message() {
    use ncm_agent::drift::{Look, look};
    use ncm_agent::jobs::{self, Spec};
    use ncm_core::protocol::Request;
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    {
        let o = &mut mock.nas.lock().unwrap().observed;
        o.database = Some(ncm_api::DatabaseInfo { kind: "mysql".into(), ..Default::default() });
        o.eadir_in_webroot = 0;
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);

    let regular = async || {
        let job = jobs::start(&mock.app, Spec::Drift, "system");
        let end = wait_job(&c, &job.id).await;
        assert_eq!(end["state"], "done", "{end}");
        end
    };
    let deep = || mock.nas.lock().unwrap().requests.iter().filter(|r| matches!(r, Request::Observe { deep: true, .. })).count();
    let told = || {
        let nas = mock.nas.lock().unwrap();
        nas.requests
            .iter()
            .filter_map(|r| if let Request::NotifyProblems { names, count } = r { Some((names.clone(), *count)) } else { None })
            .collect::<Vec<_>>()
    };
    let eadir = |n: u32| mock.nas.lock().unwrap().observed.eadir_in_webroot = n;

    // Never checked thoroughly: once, and then only when something changed.
    // What was there at the adoption is no news.
    for _ in 0..3 {
        regular().await;
        assert_eq!((deep(), told().len()), (1, 0));
    }
    assert_eq!(look(&mock.app), Look::Done, "a restart without a change checks nothing");

    // A package update, a small DSM update, a new Nextcloud: each once.
    mock.nas.lock().unwrap().facts.php_packages.insert("8.4".into(), "8.4.29-0053".into());
    assert_eq!(look(&mock.app), Look::Check);
    for expected in [2, 2] {
        regular().await;
        assert_eq!(deep(), expected);
    }
    assert_eq!(look(&mock.app), Look::Done);
    mock.nas.lock().unwrap().facts.dsm_version = "7.3.2-86009 Update 1".into();
    regular().await;
    mock.nas.lock().unwrap().observed.nextcloud_version = Some("35.0.4".into());
    for _ in 0..2 {
        regular().await;
        assert_eq!(deep(), 4);
    }

    // After a DSM update nothing is ready: the check is not lost.
    {
        let mut nas = mock.nas.lock().unwrap();
        nas.facts.dsm_version = "7.4.1-90080".into();
        nas.observe_fails = true;
    }
    assert_eq!(look(&mock.app), Look::Later);
    regular().await;
    assert_eq!(deep(), 4);
    // The helper is there, the database is not, with a problem of the moment.
    {
        let mut nas = mock.nas.lock().unwrap();
        nas.observe_fails = false;
        nas.observed.database = None;
        nas.observed.eadir_in_webroot = 3;
    }
    assert_eq!(look(&mock.app), Look::Later);
    regular().await;
    assert_eq!((deep(), told().len()), (4, 0));
    {
        let mut nas = mock.nas.lock().unwrap();
        nas.observed.database = Some(ncm_api::DatabaseInfo { kind: "mysql".into(), ..Default::default() });
        nas.observed.maintenance = true;
    }
    assert_eq!(look(&mock.app), Look::Later, "an update is under way");
    regular().await;
    assert_eq!((deep(), told().len()), (4, 0));

    // Back to normal, and the problem stays: one message, not again.
    mock.nas.lock().unwrap().observed.maintenance = false;
    assert_eq!(look(&mock.app), Look::Check);
    for _ in 0..2 {
        regular().await;
        assert_eq!(deep(), 5);
        assert_eq!(told(), [(vec!["nextcloud".to_string()], 1)]);
    }
    // Gone and back: told again. Held back by DSM: told with the next check.
    eadir(0);
    regular().await;
    eadir(2);
    mock.nas.lock().unwrap().notify_held = true;
    regular().await;
    mock.nas.lock().unwrap().notify_held = false;
    regular().await;
    regular().await;
    assert_eq!(told().len(), 3, "{:?}", told());

    // Found by a person: no message. Two at once: one message.
    eadir(0);
    regular().await;
    eadir(1);
    let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    regular().await;
    assert_eq!(told().len(), 3);
    eadir(0);
    regular().await;
    {
        let o = &mut mock.nas.lock().unwrap().observed;
        o.eadir_in_webroot = 1;
        o.integrity_ok = Some(false);
    }
    regular().await;
    assert_eq!(told().last().unwrap().1, 2, "{:?}", told());

    // An installation that moved away is left alone, and "never" is never.
    let count = told().len();
    mock.app.store.write(|s| s.instances.get_mut(&id).unwrap().moved_at = Some(1));
    mock.nas.lock().unwrap().facts.dsm_version = "7.5".into();
    assert_eq!(look(&mock.app), Look::Done);
    mock.app.store.write(|s| s.instances.get_mut(&id).unwrap().moved_at = None);
    assert_eq!(look(&mock.app), Look::Check);
    mock.app.store.write(|s| s.settings.drift_check_hours = 0);
    assert_eq!(look(&mock.app), Look::Done);
    assert_eq!(told().len(), count);
    // Only checks and messages, never a change.
    for r in &mock.nas.lock().unwrap().requests {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
        let reads = matches!(
            r,
            Request::Facts
                | Request::Discover { .. }
                | Request::Observe { .. }
                | Request::Logs { .. }
                | Request::ReadFile { .. }
                | Request::ReadBlock { .. }
                | Request::RedisSources { .. }
                | Request::NotifyProblems { .. }
        );
        assert!(reads, "{r:?}");
    }
}

/// The final state goes online once: no later package replaces it, not even
/// while it is in maintenance mode.
#[tokio::test(flavor = "multi_thread")]
async fn a_live_installation_is_never_replaced() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let pass = ncm_core::movepkg::passphrase_from(&[14; 30]);
    let mut dirs = Vec::new();
    for final_state in [false, true] {
        let body = json!({ "target_dir": "/volume1/backup", "passphrase": pass, "final_state": final_state });
        let made = c.call("POST", &format!("/api/v1/instances/{id}/move-packages"), Some(body)).await.unwrap();
        dirs.push(wait_job(&c, made.body["id"].as_str().unwrap()).await["result"]["dir"].as_str().unwrap().to_string());
    }
    let import = |dir: &str| Some(json!({ "dir": dir, "passphrase": pass }));
    // Trial, then final state: the usual way.
    for dir in &dirs {
        let job = c.call("POST", "/api/v1/move/import", import(dir)).await.unwrap();
        let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
        assert_eq!(done["state"], "done", "{done}");
        assert_eq!(done["result"]["leftovers"]["settings"][0]["app"], "previewgenerator");
    }
    for maintenance in [false, true] {
        mock.app.store.write(|s| {
            let mut seen = s.instances[&id].observed.clone().expect("checked");
            seen.maintenance = maintenance;
            s.instances.values_mut().find(|r| r.path == "/volume1/web/moved").expect("imported").observed = Some(seen);
        });
        let before = mock.nas.lock().unwrap().imported.len();
        for dir in &dirs {
            let job = c.call("POST", "/api/v1/move/inspect", import(dir)).await.unwrap();
            let report = wait_job(&c, job.body["id"].as_str().unwrap()).await["result"].clone();
            let taken = |x: &Value| x["key"] == "move-check-webroot-taken" && x["state"] == "critical";
            assert!(report["checks"].as_array().unwrap().iter().any(taken), "{report}");
            let job = c.call("POST", "/api/v1/move/import", import(dir)).await.unwrap();
            assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["error"]["code"], "move-not-ready");
        }
        assert_eq!(mock.nas.lock().unwrap().imported.len(), before, "nothing was touched");
    }
}

/// A trial import that stops halfway is listed, does not block a new try
/// and can be discarded.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_import_can_be_discarded() {
    use ncm_core::protocol::{MoveImportPart as Part, Request};
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("GET", "/api/v1/move/unfinished", None).await.unwrap().body, json!([]));
    let wanted = Some(json!({ "path": "/volume1/web/moved" }));
    let no = c.call("POST", "/api/v1/move/unfinished/discard", wanted.clone()).await.unwrap();
    assert_eq!((no.status, no.body["code"].as_str()), (403, Some("step-up-required")));
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let no = c.call("POST", "/api/v1/move/unfinished/discard", wanted.clone()).await.unwrap();
    assert_eq!((no.status, no.body["code"].as_str()), (409, Some("move-not-trial")));
    let pass = ncm_core::movepkg::passphrase_from(&[15; 30]);
    let made = c
        .call(
            "POST",
            &format!("/api/v1/instances/{id}/move-packages"),
            Some(json!({ "target_dir": "/volume1/backup", "passphrase": pass })),
        )
        .await
        .unwrap();
    let dir = wait_job(&c, made.body["id"].as_str().unwrap()).await["result"]["dir"].as_str().unwrap().to_string();
    let import = Some(json!({ "dir": dir, "passphrase": pass }));
    let records = vec![json!({ "path": "/volume1/web/moved", "kind": "native", "php": "8.4" })];
    let stop = || async {
        {
            let mut nas = mock.nas.lock().unwrap();
            nas.import_fails = Some(Part::Database);
            nas.import_records.clone_from(&records);
        }
        let job = c.call("POST", "/api/v1/move/import", import.clone()).await.unwrap();
        let failed = wait_job(&c, job.body["id"].as_str().unwrap()).await;
        assert_eq!(failed["error"]["code"], "move-database-import", "{failed}");
        mock.nas.lock().unwrap().import_fails = None;
    };
    stop().await;
    let list = c.call("GET", "/api/v1/move/unfinished", None).await.unwrap().body;
    conforms_list("MoveUnfinished", &list);
    assert_eq!(list[0]["path"], "/volume1/web/moved");

    // A search finds the half folder: still no obstacle for a new try.
    let halfway = "0123456789ab".to_string();
    mock.app.store.write(|s| {
        let mut r = s.instances[&id].clone();
        r.id.clone_from(&halfway);
        r.path = "/volume1/web/moved".into();
        r.adopted = false;
        r.observed.as_mut().expect("checked").maintenance = true;
        s.instances.insert(halfway.clone(), r);
    });
    let job = c.call("POST", "/api/v1/move/inspect", import.clone()).await.unwrap();
    let report = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert!(report["result"]["checks"].as_array().unwrap().iter().all(|x| x["state"] != "critical"), "{report}");
    mock.app.store.write(|s| s.instances.remove(&halfway));

    let job = c.call("POST", "/api/v1/move/unfinished/discard", wanted.clone()).await.unwrap();
    assert_eq!(job.status, 200, "{job:?}");
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let asked = mock.nas.lock().unwrap().requests.iter().any(|r| {
        matches!(r, Request::MoveDiscard { instance } if instance.path == "/volume1/web/moved" && instance.php == "8.4" && instance.kind == ncm_api::InstanceKind::Native)
    });
    assert!(asked);
    // Finished later on, it is a trial like any other and not listed here.
    let job = c.call("POST", "/api/v1/move/import", import.clone()).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    assert_eq!(c.call("GET", "/api/v1/move/unfinished", None).await.unwrap().body, json!([]));
}

/// Other folders on the new NAS: the checks and the import use the folders
/// here; the target follows the folders and the PHP profile's name.
#[tokio::test(flavor = "multi_thread")]
async fn a_package_moves_to_other_folders() {
    use ncm_core::protocol::Request;
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    let pass = ncm_core::movepkg::passphrase_from(&[8; 30]);
    let made = c
        .call(
            "POST",
            &format!("/api/v1/instances/{id}/move-packages"),
            Some(json!({ "target_dir": "/volume1/backup", "passphrase": pass })),
        )
        .await
        .unwrap();
    let dir = wait_job(&c, made.body["id"].as_str().unwrap()).await["result"]["dir"].as_str().unwrap().to_string();
    let bad = c
        .call("POST", "/api/v1/move/inspect", Some(json!({ "dir": dir, "passphrase": pass, "path_map": { "/etc": "/volume1/x" } })))
        .await
        .unwrap();
    assert_eq!((bad.status, bad.body["code"].as_str()), (400, Some("move-path-map-invalid")));
    let map = json!({ "/volume1/web/moved": "/volume1/web/cloud" });
    let inspect = c.call("POST", "/api/v1/move/inspect", Some(json!({ "dir": dir, "passphrase": pass, "path_map": map }))).await.unwrap();
    let report = wait_job(&c, inspect.body["id"].as_str().unwrap()).await;
    assert_eq!(report["result"]["webroot"], "/volume1/web/cloud", "{report}");
    assert_eq!(report["result"]["profile"]["paths"]["webroot"], "/volume1/web/cloud");
    let job = c.call("POST", "/api/v1/move/import", Some(json!({ "dir": dir, "passphrase": pass, "path_map": map }))).await.unwrap();
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!(done["state"], "done", "{done}");
    let requests = mock.nas.lock().unwrap().requests.clone();
    let maps: Vec<_> =
        requests.iter().filter_map(|r| if let Request::MoveImport { path_map, .. } = r { Some(path_map.clone()) } else { None }).collect();
    assert!(!maps.is_empty() && maps.iter().all(|m| m.get("/volume1/web/moved").map(String::as_str) == Some("/volume1/web/cloud")));
    // The service gets the imported profile and the folder here.
    let service = requests.iter().find_map(|r| match r {
        Request::WebStation { call: ncm_core::protocol::WebStation::CreateService { root, php_profile, .. }, .. } => {
            Some((root.clone(), php_profile.clone()))
        }
        _ => None,
    });
    assert_eq!(service, Some(("/volume1/web/cloud".to_string(), "2fe24e96-58dc-418d-a3ee-844c0b944456".to_string())));
    let list = c.call("GET", "/api/v1/instances", None).await.unwrap().body;
    assert!(list.as_array().unwrap().iter().any(|i| i["path"] == "/volume1/web/cloud"));
    let rec = mock.app.store.read(|s| s.instances.values().find(|r| r.path == "/volume1/web/cloud").and_then(|r| r.profile.clone()));
    assert_eq!(rec.map(|p| p.runtime.php_profile), Some("NC-moved".to_string()));
}

/// A PHP profile shared with another website: a PHP change says so, and
/// the installation can get a profile of its own first; the target follows
/// its name, and the next change leaves the shared one alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_shared_php_profile_can_become_its_own() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    {
        let mut nas = mock.nas.lock().unwrap();
        let w = nas.observed.web_service.as_mut().unwrap();
        w.profile_shared_with = vec!["/volume1/web/blog".into()];
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let mut p = c.call("GET", &format!("/api/v1/instances/{id}/profile"), None).await.unwrap().body;
    p["php"]["memory_limit"] = json!("2G");
    p["kept"]["php_ini"].as_object_mut().unwrap().remove("memory_limit");
    let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({"profile": p, "areas": ["php"]}))).await.unwrap();
    assert_eq!(plan.status, 200, "{}", plan.body);
    assert!(plan.body["warnings"].as_array().unwrap().iter().any(|w| w == "plan-php-profile-shared"), "{}", plan.body);
    let own = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({"own_php_profile": true}))).await.unwrap();
    assert_eq!(own.status, 200, "{}", own.body);
    conforms("Plan", &own.body);
    let changes = own.body["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["title"], "change-php-profile-own");
    let up = c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    assert_eq!(up.status, 200);
    let job = c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({"plan": own.body["id"]}))).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let p = c.call("GET", &format!("/api/v1/instances/{id}/profile"), None).await.unwrap().body;
    assert!(p["runtime"]["php_profile"].as_str().unwrap().starts_with("NC-"), "{}", p["runtime"]);
}

/// The user's own lines in `/etc/sysctl.conf` and their own DSM task count:
/// neither the checks nor the improvements ask for what is there already.
/// And a value that lives in a part left as found can still be changed.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_user_set_up_is_not_recommended_again() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    {
        let mut nas = mock.nas.lock().unwrap();
        let own = ncm_api::KernelSettings::default().values;
        nas.observed.sysctl = own.clone();
        nas.observed.sysctl_file = own;
        nas.observed.background_mode = Some("cron".into());
        nas.observed.app_config.insert("core.backgroundjobs_mode".into(), "cron".into());
        nas.cron = Some(ncm_api::CronTaskInfo {
            name: "My cron".into(),
            enabled: true,
            command: "php84 -f /volume1/web/nextcloud/cron.php".into(),
            interval_minutes: 5,
            mail_on_error: true,
        });
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let report = c.call("GET", &format!("/api/v1/instances/{id}/settings"), None).await.unwrap().body;
    conforms("SettingsReport", &report);
    let state = |key: &str| report["settings"].as_array().unwrap().iter().find(|x| x["key"] == key).unwrap().clone();
    for key in ["kept.leave_sysctl", "kept.leave_cron"] {
        assert_eq!(state(key)["own_choice"], false, "{}", state(key));
    }
    // The web server really lacks something, and the card says what.
    let web = state("kept.leave_web_conf");
    assert_eq!(web["own_choice"], true, "{web}");
    assert!(web["differences"].as_array().unwrap().iter().any(|d| d["name"] == "ServerName" && d["current"].is_null()), "{web}");
    let detail = c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body;
    for check in ["upd.sysctl", "upd.cron_php", "upd.cron_task"] {
        let f = detail["findings"].as_array().unwrap().iter().find(|f| f["id"] == check);
        assert!(f.is_none_or(|f| f["severity"] == "ok"), "{f:?}");
    }
    // A new memory limit for occ: its file is written although the part was left.
    let mut p = detail["profile"].clone();
    assert_eq!(p["kept"]["leave_php_cli"], true);
    p["php"]["cli_memory_limit"] = json!("1G");
    let plan = c
        .call(
            "POST",
            &format!("/api/v1/instances/{id}/plan"),
            Some(json!({ "profile": p, "areas": ["php"], "only": ["php.cli_memory_limit"] })),
        )
        .await
        .unwrap();
    assert_eq!(plan.status, 200, "{plan:?}");
    let titles: Vec<&str> = plan.body["changes"].as_array().unwrap().iter().filter_map(|x| x["title"].as_str()).collect();
    assert_eq!(titles, ["change-php-cli"]);
    // More Nextcloud values: every one the card names is in the preview, and
    // what Nextcloud does anyway is not.
    let more = state("kept.nextcloud_unset");
    let named: Vec<&str> = more["differences"].as_array().unwrap().iter().filter_map(|d| d["name"].as_str()).collect();
    assert!(named.contains(&"activity_expire_days") && !named.contains(&"trashbin_retention_obligation"), "{named:?}");
    let mut p = detail["profile"].clone();
    let left: Vec<_> = p["kept"]["nextcloud_unset"].as_array().unwrap().clone();
    p["kept"]["nextcloud_unset"] = left.into_iter().filter(|k| !named.contains(&k.as_str().unwrap())).collect();
    let body = json!({ "profile": p, "areas": ["nextcloud"], "only": ["kept.nextcloud_unset"] });
    let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(body)).await.unwrap();
    let diffs: Vec<&str> = plan.body["changes"].as_array().unwrap().iter().filter_map(|x| x["diff"].as_str()).collect();
    for name in &named {
        let key = name.trim_start_matches("app:").rsplit('.').next().unwrap();
        assert!(diffs.iter().any(|d| d.contains(key)), "{name} is not planned: {diffs:?}");
    }
    assert!(!diffs.iter().any(|d| d.contains("trashbin")), "{diffs:?}");
}

/// Nobody is left alone with a finding: each has a button that really changes
/// something, or a guide. Checked by asking for every single plan.
#[tokio::test(flavor = "multi_thread")]
async fn every_finding_has_a_working_fix_or_a_guide() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    {
        let o = &mut mock.nas.lock().unwrap().observed;
        // A Redis and a database of the user's own, and a quota Nextcloud misreads.
        for k in ["memcache.locking", "memcache.distributed"] {
            o.system_config.insert(k.into(), json!("\\OC\\Memcache\\Redis"));
        }
        o.system_config.insert("redis".into(), json!({ "host": "192.0.2.50", "port": 6379 }));
        o.system_config.insert("dbhost".into(), json!("localhost:/volume1/docker/own/sockets/mysqld.sock"));
        o.system_config.insert("trusted_proxies".into(), json!(["10.0.0.0/8"]));
        o.redis =
            Some(ncm_api::RedisInfo { maxmemory: Some(0), used_memory: Some(5), policy: Some("allkeys-lru".into()), ..Default::default() });
        o.database = Some(ncm_api::DatabaseInfo {
            kind: "mysql".into(),
            variables: [
                ("transaction_isolation", "REPEATABLE-READ"),
                ("innodb_buffer_pool_size", "134217728"),
                ("log_bin", "ON"),
                ("binlog_expire_logs_seconds", "0"),
            ]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into(),
            ..Default::default()
        });
        o.app_config.insert("files.default_quota".into(), "200,3 MB".into());
        o.fpm.as_mut().unwrap().max_children = 4;
        o.runtime = Some(ncm_api::RuntimeStats { opcache_used_percent: Some(99.0), ..Default::default() });
        o.setup_checks = vec![ncm_api::SetupCheck {
            category: "x".into(),
            name: "Example".into(),
            severity: "error".into(),
            description: "Broken.".into(),
        }];
        o.integrity_ok = Some(false);
        o.eadir_in_webroot = 0;
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let detail = c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body;
    conforms("InstanceDetail", &detail);
    let report = c.call("GET", &format!("/api/v1/instances/{id}/settings"), None).await.unwrap().body;
    conforms("SettingsReport", &report);
    let states = report["settings"].as_array().unwrap();
    let mut guided = Vec::new();
    for f in detail["findings"].as_array().unwrap().iter().filter(|f| f["severity"] != "ok") {
        let name = f["id"].as_str().unwrap();
        if f["fixable"] == false {
            let text = f["guide"]["text"].as_str().unwrap_or_else(|| panic!("{name}: no fix and no guide"));
            guided.push((name, text));
            continue;
        }
        // What an adoption took over never stops other changes.
        let valid = c.call("POST", &format!("/api/v1/validate?instance={id}"), Some(detail["profile"].clone())).await.unwrap().body;
        assert_eq!(valid["ok"], true, "{valid}");
        // The plan the page asks for.
        let mut p = detail["profile"].clone();
        let keys: Vec<&str> = f["settings"].as_array().map(|a| a.iter().filter_map(|k| k.as_str()).collect()).unwrap_or_default();
        let body = if keys.is_empty() {
            json!({ "findings": [name] })
        } else {
            let mut areas = Vec::new();
            for s in states.iter().filter(|s| keys.contains(&s["key"].as_str().unwrap())) {
                areas.push(s["area"].clone());
                let pointer = format!("/{}", s["key"].as_str().unwrap().replace('.', "/"));
                if let Some(v) = report["recommended"].pointer(&pointer) {
                    *p.pointer_mut(&pointer).unwrap() = v.clone();
                }
                if let (Some(unset), Some(list)) = (s["unset_key"].as_str(), p["kept"]["nextcloud_unset"].as_array_mut()) {
                    list.retain(|k| k != unset);
                }
                if let Some(ini) = s["unset_key"].as_str().and_then(|k| k.strip_prefix("php:")) {
                    p["kept"]["php_ini"].as_object_mut().unwrap().remove(ini);
                }
            }
            json!({ "profile": p, "areas": areas, "only": keys })
        };
        let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(body)).await.unwrap();
        assert_eq!(plan.status, 200, "{name}: {plan:?}");
        assert!(!plan.body["changes"].as_array().unwrap().is_empty(), "{name}: a button that does nothing: {f} {}", plan.body);
        if name == "sec.quota_format" {
            assert_eq!((f["severity"].as_str(), f["own_choice"].as_bool()), (Some("warning"), Some(false)), "{f}");
            let diff = plan.body["changes"][0]["diff"].as_str().unwrap();
            assert!(diff.contains("default_quota") && diff.contains("200.3 MB"), "{diff}");
            assert_eq!(plan.body["changes"].as_array().unwrap().len(), 1);
        }
    }
    for own in ["perf.redis_unlimited", "perf.redis_eviction", "db.transaction_isolation", "sec.trusted_proxies", "perf.fpm_workers"] {
        assert!(guided.iter().any(|(name, _)| *name == own), "{own}: {guided:?}");
    }
    for fixed in ["sec.https", "perf.memcache_local", "upd.cron_task", "sec.quota_format"] {
        assert!(!guided.iter().any(|(name, _)| *name == fixed), "{fixed}: {guided:?}");
    }
    assert!(!guided.iter().any(|(_, text)| *text == "guide-default"), "{guided:?}");
    let pool = detail["findings"].as_array().unwrap().iter().find(|f| f["id"] == "db.buffer_pool").unwrap();
    assert_eq!(pool["guide"]["snippets"][0]["text"], "innodb_buffer_pool_size = 256M", "{pool}");
    // The text of every guide exists in both languages.
    for file in ["en", "de"] {
        let ftl = std::fs::read_to_string(format!("{}/../../locales/{file}/manager.ftl", env!("CARGO_MANIFEST_DIR"))).unwrap();
        for (name, text) in &guided {
            assert!(ftl.contains(&format!("\n{text} = ")), "{name}: {text} missing in {file}");
        }
    }
    // Improvements of the user's own database say how, instead of a button.
    let pool = states.iter().find(|s| s["key"] == "database.buffer_pool_size").unwrap();
    assert!(pool["guide"]["snippets"][0]["text"].as_str().unwrap().starts_with("innodb_buffer_pool_size = "), "{pool}");
}

/// After an update of the PHP package Web Station no longer offers `redis`:
/// the fix adds the entry, alone and without maintenance mode.
#[tokio::test(flavor = "multi_thread")]
async fn web_station_offers_redis_again() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    {
        let o = &mut mock.nas.lock().unwrap().observed;
        o.redis_in_extension_list = Some(false);
        o.php_extensions_fpm.push("redis".into());
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let finding = async || {
        let detail = c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body;
        detail["findings"].as_array().unwrap().iter().find(|f| f["id"] == "upd.redis_extension_list").unwrap().clone()
    };
    let f = finding().await;
    assert_eq!((f["severity"].as_str(), f["fixable"].as_bool()), (Some("warning"), Some(true)), "{f}");
    let body = json!({ "findings": ["upd.redis_extension_list"] });
    let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(body)).await.unwrap().body;
    conforms("Plan", &plan);
    let changes = plan["changes"].as_array().unwrap();
    assert_eq!((changes.len(), changes[0]["title"].as_str()), (1, Some("change-extension-list")), "{plan}");
    assert!(changes[0]["target"].as_str().unwrap().starts_with("PHP8.4/") && plan["maintenance"] == false, "{plan}");
    c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    let job = c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({ "plan": plan["id"] }))).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    assert_eq!(finding().await["severity"], "ok");
}

/// Only `open_basedir` changes, or only an extension: every PHP value of the
/// profile stays (up to 0.6.7 the first lost all of them). A profile that
/// lost its values is found, and the target brings them back.
#[tokio::test(flavor = "multi_thread")]
async fn a_profile_change_never_drops_other_values() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let values = json!({
        "memory_limit": "1G", "upload_max_filesize": "16G", "post_max_size": "16G", "max_execution_time": "3600",
        "max_input_time": "3600", "opcache.memory_consumption": "256", "opcache.interned_strings_buffer": "32", "max_file_uploads": "50",
    });
    {
        let o = &mut mock.nas.lock().unwrap().observed;
        for (k, v) in values.as_object().unwrap() {
            o.php_fpm.insert(k.clone(), v.as_str().unwrap().into());
        }
        o.php_extensions_fpm = ["apcu", "curl", "gd", "redis"].map(String::from).to_vec();
        o.system_config.insert("memcache.locking".into(), json!("\\OC\\Memcache\\Redis"));
        o.system_config.insert("redis".into(), json!({ "host": "192.0.2.50", "port": 6379 }));
        o.web_profile = Some(json!({
            "profile_name": "Nextcloud", "open_basedir": o.open_basedir, "custom_open_basedir": true, "enable_cache": true,
            "extensions": ["curl", "gd", "redis"], "php_settings": values,
            "fpm_settings": { "mode": "dynamic", "max_children": 20, "start_servers": 2, "min_spare_servers": 1, "max_spare_servers": 3 },
        }));
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    let settings = || mock.nas.lock().unwrap().observed.web_profile.as_ref().unwrap()["php_settings"].clone();
    let check = async || {
        let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
        assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
        c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body
    };
    let severity = |detail: &Value, key: &str| {
        detail["findings"].as_array().unwrap().iter().find(|f| f["id"] == key).map(|f| f["severity"].as_str().unwrap().to_string())
    };
    let apply = async |body: Value| {
        let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(body)).await.unwrap().body;
        let job = c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({ "plan": plan["id"] }))).await.unwrap();
        assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
        plan
    };
    let detail = check().await;
    for key in ["upd.fpm_redis", "upd.php_profile_lost"] {
        assert_eq!(severity(&detail, key).as_deref(), Some("ok"), "{key}");
    }

    // open_basedir alone.
    let mut p = detail["profile"].clone();
    p["kept"]["open_basedir"] = json!("");
    let plan = apply(json!({ "profile": p, "areas": ["php"], "only": ["kept.open_basedir"] })).await;
    assert_eq!(plan["changes"].as_array().unwrap().len(), 1, "{plan}");
    assert_eq!(settings(), values);

    // Web Station saved the profile without redis: only that comes back.
    {
        let o = &mut mock.nas.lock().unwrap().observed;
        o.php_extensions_fpm.retain(|e| e != "redis");
        o.web_profile.as_mut().unwrap()["extensions"] = json!(["curl", "gd"]);
        o.redis_in_extension_list = Some(false);
    }
    assert_eq!(severity(&check().await, "upd.fpm_redis").as_deref(), Some("critical"));
    let plan = apply(json!({ "findings": ["upd.fpm_redis"] })).await;
    let titles: Vec<&str> = plan["changes"].as_array().unwrap().iter().filter_map(|x| x["title"].as_str()).collect();
    assert_eq!(titles, ["change-extension-list", "change-php-profile"]);
    assert_eq!(settings(), values);
    assert_eq!(severity(&check().await, "upd.fpm_redis").as_deref(), Some("ok"));

    // What an older version did: the values are gone, the target knows them.
    {
        let o = &mut mock.nas.lock().unwrap().observed;
        o.web_profile.as_mut().unwrap()["php_settings"] = json!({});
        // PHP falls back to its own defaults.
        for (k, v) in [("memory_limit", "128M"), ("upload_max_filesize", "32M"), ("post_max_size", "32M")] {
            o.php_fpm.insert(k.into(), v.into());
        }
        for (k, v) in [("max_execution_time", "240"), ("max_input_time", "240"), ("opcache.memory_consumption", "128")] {
            o.php_fpm.insert(k.into(), v.into());
        }
        o.php_fpm.insert("opcache.interned_strings_buffer".into(), "8".into());
    }
    assert_eq!(severity(&check().await, "upd.php_profile_lost").as_deref(), Some("critical"));
    apply(json!({ "findings": ["upd.php_profile_lost"] })).await;
    let back = settings();
    for key in ["memory_limit", "upload_max_filesize", "max_execution_time", "opcache.memory_consumption"] {
        assert_eq!(back[key], values[key], "{key}: {back}");
    }
    assert_eq!(severity(&check().await, "upd.php_profile_lost").as_deref(), Some("ok"));
}

/// The user's own `user_settings.ini` for the command line: the preview says
/// which value it replaces and where that came from, repeats nothing, and a
/// part whose values got lost with that file can be asked for again.
#[tokio::test(flavor = "multi_thread")]
async fn the_users_command_line_files_are_named_not_hidden() {
    use ncm_core::config::cli_ini::parse;
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let user = "extension = apcu.so\nextension = redis.so\n[apc]\napc.shm_size = 1G\napc.enable_cli = 1\n[core]\nmemory_limit = 20G\n";
    {
        let o = &mut mock.nas.lock().unwrap().observed;
        o.php_cli_files = Some(vec![
            parse("php.ini", "memory_limit = 128M\napc.enable_cli = 0\n"),
            parse("extension.ini", "extension = curl.so\n"),
            parse("timezone.ini", "date.timezone = Europe/Amsterdam\n"),
            parse("user_settings.ini", user),
        ]);
        o.php_extensions_cli.extend(["apcu".into(), "redis".into()]);
        for (k, v) in [("memory_limit", "20G"), ("apc.enable_cli", "1"), ("date.timezone", "Europe/Amsterdam")] {
            o.php_cli.insert(k.into(), v.into());
        }
        o.system_config.insert("memcache.local".into(), json!("\\OC\\Memcache\\APCu"));
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let check = async || {
        let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
        assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
        c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body
    };
    let detail = check().await;
    conforms("InstanceDetail", &detail);
    let find = |detail: &Value, key: &str| detail["findings"].as_array().unwrap().iter().find(|f| f["id"] == key).cloned();
    // More than the NAS's memory: told, with the file that says so.
    let over = find(&detail, "perf.cli_memory_over_ram").unwrap();
    assert_eq!(over["severity"], "warning", "{over}");
    assert_eq!((over["args"]["file"].as_str(), over["settings"][0].as_str()), (Some("user_settings.ini"), Some("php.cli_memory_limit")));
    let report = c.call("GET", &format!("/api/v1/instances/{id}/settings"), None).await.unwrap().body;
    let state = |key: &str| report["settings"].as_array().unwrap().iter().find(|x| x["key"] == key).unwrap().clone();
    assert_eq!(state("kept.leave_php_cli")["own_choice"], false);
    let memory = state("php.cli_memory_limit");
    assert_eq!((memory["over_ram"].as_bool(), memory["importance"].as_str()), (Some(true), Some("advised")), "{memory}");
    // A state from before 0.6.6 is checked again before the preview.
    mock.app.store.write(|s| s.instances.get_mut(&id).unwrap().observed.as_mut().unwrap().php_cli_files = None);
    let mut p = detail["profile"].clone();
    p["php"]["cli_memory_limit"] = json!("2G");
    let plan = async |p: &Value, area: &str, key: &str| {
        let body = json!({ "profile": p, "areas": [area], "only": [key] });
        let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(body)).await.unwrap();
        assert_eq!(plan.status, 200, "{plan:?}");
        conforms("Plan", &plan.body);
        plan.body
    };
    // The whole part: a zone with the same rules is no change.
    let mut whole = p.clone();
    whole["kept"]["leave_php_cli"] = json!(false);
    whole["php"]["timezone"] = json!("Europe/Berlin");
    let body = json!({ "profile": whole, "areas": ["system"] });
    let full = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(body)).await.unwrap().body;
    let diff = full["changes"][0]["diff"].as_str().unwrap();
    assert!(diff.contains("+memory_limit = 2G") && !diff.contains("timezone"), "{diff}");
    let one = plan(&p, "php", "php.cli_memory_limit").await;
    let changes = one["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{one}");
    let expected = json!([{ "name": "memory_limit", "current": "20G", "wanted": "2G", "source": "user_settings.ini" }]);
    assert_eq!(changes[0]["values"], expected);
    let diff = changes[0]["diff"].as_str().unwrap();
    assert!(diff.contains("+memory_limit = 2G") && !diff.contains("+extension") && !diff.contains("+apc."), "{diff}");
    c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    let job = c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({ "plan": one["id"] }))).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let detail = check().await;
    assert_eq!(find(&detail, "perf.cli_memory_over_ram").unwrap()["severity"], "ok");
    // Only the value was taken, not the part; asking again changes nothing.
    assert_eq!(detail["profile"]["kept"]["leave_php_cli"], true);
    let again = plan(&detail["profile"], "php", "php.cli_memory_limit").await;
    assert_eq!(again["changes"].as_array().unwrap().len(), 0, "{again}");
    assert_eq!(again["warnings"], json!([]));
    // The user removes the file: the extensions are missing and come back.
    {
        let o = &mut mock.nas.lock().unwrap().observed;
        o.php_cli_files.as_mut().unwrap().retain(|f| f.file != "user_settings.ini");
        o.php_extensions_cli.retain(|e| e != "apcu" && e != "redis");
        o.php_cli.insert("apc.enable_cli".into(), "0".into());
    }
    let detail = check().await;
    assert_eq!(find(&detail, "perf.cli_extensions").unwrap()["severity"], "critical");
    let mut p = detail["profile"].clone();
    p["kept"]["leave_php_cli"] = json!(false);
    let back = plan(&p, "system", "kept.leave_php_cli").await;
    let diff = back["changes"][0]["diff"].as_str().unwrap();
    assert!(diff.contains("+extension = apcu.so") && diff.contains("+apc.enable_cli = 1") && !diff.contains("-memory_limit"), "{diff}");
}

/// A target saved by an older version names `localhost` as database host;
/// the next check gives it the socket `dbhost` names, so recommendations and
/// plans use the real socket.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_target_learns_the_database_socket() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    mock.app.store.write(|s| {
        let r = s.instances.get_mut(&id).unwrap();
        r.profile.as_mut().unwrap().database.host = "localhost".into();
    });
    let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let p = c.call("GET", &format!("/api/v1/instances/{id}/profile"), None).await.unwrap().body;
    assert_eq!(p["database"]["host"], "localhost:/run/mysqld/mysqld10.sock", "{}", p["database"]);
    // PHP's current socket, written differently before, stays as found.
    mock.app.store.write(|s| {
        let r = s.instances.get_mut(&id).unwrap();
        r.profile.as_mut().unwrap().database.host = "localhost".into();
        let o = r.observed.as_mut().unwrap();
        o.php_fpm.insert("mysqli.default_socket".into(), "/volume1/x/sockets/mysqld/mysqld.sock".into());
    });
    mock.nas.lock().unwrap().observed.php_fpm.insert("mysqli.default_socket".into(), "/volume1/x/sockets/mysqld/mysqld.sock".into());
    let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let p = c.call("GET", &format!("/api/v1/instances/{id}/profile"), None).await.unwrap().body;
    assert_eq!(p["kept"]["php_ini"]["mysqli.default_socket"], "/volume1/x/sockets/mysqld/mysqld.sock", "{}", p["kept"]);
}

/// Right after the first sign-in: the page gets its answers while the search
/// runs, finds what is already there and joins the running search.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_loads_while_the_search_runs() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    // A search that does not end (as if a check hung on the NAS).
    let running = ncm_api::Job {
        id: "discover-1-x".into(),
        kind: "discover".into(),
        instance: None,
        state: ncm_api::JobState::Running,
        created_at: 1,
        updated_at: 1,
        user: "admin".into(),
        steps: Vec::new(),
        error: None,
        result: None,
    };
    mock.app.jobs.lock().unwrap().insert(running.id.clone(), running);
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!((job.status, job.body["id"].as_str()), (200, Some("discover-1-x")), "joins the running search");
    assert_eq!(c.call("GET", "/api/v1/info", None).await.unwrap().status, 200);
    assert_eq!(c.call("GET", "/api/v1/instances", None).await.unwrap().status, 200);
    // Once it has ended, a new search starts.
    mock.app.jobs.lock().unwrap().get_mut("discover-1-x").unwrap().state = ncm_api::JobState::Failed;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_ne!(job.body["id"], "discover-1-x");
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");

    // A folder the user names must be on a volume.
    let bad = c.call("POST", "/api/v1/instances/discover", Some(json!({ "path": "/etc" }))).await.unwrap();
    assert_eq!((bad.status, bad.body["code"].as_str()), (400, Some("path-invalid")));
    let named = c.call("POST", "/api/v1/instances/discover", Some(json!({ "path": "/volume1/apps/nextcloud" }))).await.unwrap();
    assert_eq!(wait_job(&c, named.body["id"].as_str().unwrap()).await["state"], "done");

    // Adding a package source needs the password.
    let r = c.call("POST", "/api/v1/package-sources/synocommunity", None).await.unwrap();
    assert_eq!((r.status, r.body["code"].as_str()), (403, Some("step-up-required")));
}

#[tokio::test(flavor = "multi_thread")]
async fn devices_sign_their_requests() {
    let mock = start(Options::default()).await;
    let c = admin(&mock.base()).await;
    // Remote access is switched on in the DSM window, with the password.
    let window = reqwest_like(mock.base());
    let (status, _) = window("POST", "/api/v1/devices/pairing", None, &[("x-ncm-client", "app")]).await;
    assert_eq!(status, 401);
    mock.app.store.write(|s| s.settings.remote_access = true);
    let offer = c.call("POST", "/api/v1/devices/pairing", None).await.unwrap();
    assert_eq!((offer.status, offer.body["code"].as_str()), (403, Some("step-up-required")));
    c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    let offer = c.call("POST", "/api/v1/devices/pairing", None).await.unwrap();
    assert_eq!(offer.status, 200, "{offer:?}");
    conforms("PairingOffer", &offer.body);
    let qr = offer.body["qr"].as_str().unwrap();
    // The QR code names the NAS; the test talks to the mock instead.
    let mut payload: Value = serde_json::from_str(qr).unwrap();
    payload["url"] = json!(format!("{}{}", mock.base(), ncm_client::GATEWAY));
    payload["pin"] = json!("");
    // The code names the local network first, then the internet.
    let ways: Vec<String> = serde_json::from_value(payload["addresses"].clone()).unwrap();
    assert_eq!(ways.last().map(String::as_str), Some("https://nas.example.com:5001"), "{ways:?}");
    // Nobody answers at the first address: the next one is used.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    payload["addresses"] = json!([format!("http://{closed}"), mock.base()]);
    let key: Arc<dyn ncm_client::Signer> = Arc::new(SoftwareKey::generate());
    let (device, answer) = Client::pair(&payload.to_string(), "Phone", key.clone()).await.unwrap();
    assert_eq!(answer.user, ADMIN);
    // Both addresses are kept, and a later start finds the NAS again.
    assert_eq!(device.saved().addresses.len(), 2);
    let later = Client::device(&device.saved(), key.clone()).unwrap();
    assert_eq!(later.info().await.unwrap().session.user, ADMIN);
    let info = device.info().await.unwrap();
    assert_eq!(info.session.mode, ncm_api::AuthMode::Device);
    // The query is part of the signed text.
    let with_query = device.call("GET", "/api/v1/info?probe=1", None).await.unwrap();
    assert_eq!(with_query.status, 200, "{with_query:?}");
    // Single use.
    assert!(Client::pair(&payload.to_string(), "Again", key.clone()).await.is_err());
    // The short code alone, with the address typed; spaces from copying do
    // not matter. It is no pairing text, and half a text is not one either.
    let code = c.call("POST", "/api/v1/devices/pairing", None).await.unwrap().body["code"].as_str().unwrap().to_string();
    for text in [code.as_str(), &payload.to_string()[..40]] {
        let refused = Client::pair(text, "Laptop", key.clone()).await.err().unwrap();
        assert_eq!(refused.key(), "error-pairing-text");
    }
    let wrong = Client::pair_with_code(&mock.base(), None, "xyz-xyz", "Laptop", key.clone()).await.err().unwrap();
    assert_eq!(wrong.key(), "error-pairing-code");
    let typed = format!(" {} {}\n", &code[..5], &code[5..]);
    let (laptop, _) = Client::pair_with_code(&mock.base(), None, &typed, "Laptop", key.clone()).await.unwrap();
    assert_eq!(laptop.info().await.unwrap().session.mode, ncm_api::AuthMode::Device);
    laptop.unpair().await.unwrap();
    // Device requests without the right signature are refused.
    let (status, body) = window(
        "GET",
        "/api/v1/info",
        None,
        &[
            ("x-ncm-client", "app"),
            ("x-ncm-device", Box::leak(answer.device_id.clone().into_boxed_str())),
            ("x-ncm-time", "1"),
            ("x-ncm-nonce", "aaaaaaaaaaaaaaaaaaaa"),
            ("x-ncm-signature", "AAAA"),
        ],
    )
    .await;
    assert_eq!(status, 401);
    assert!(body["code"].as_str().unwrap().starts_with("auth-"));
    // Devices cannot make pairing codes or switch remote access on.
    let refused = device.call("POST", "/api/v1/devices/pairing", None).await.unwrap();
    assert_eq!(refused.status, 403);
    // Revoking another device and changing settings need the password again;
    // giving up its own pairing does not (tested at the end).
    let refused = device.call("DELETE", "/api/v1/devices/another-device", None).await.unwrap();
    assert_eq!((refused.status, refused.body["code"].as_str()), (403, Some("step-up-required")));
    let settings = device.call("GET", "/api/v1/settings", None).await.unwrap().body;
    let mut changed = settings.clone();
    changed["drift_check_hours"] = json!(12);
    let refused = device.call("PUT", "/api/v1/settings", Some(changed)).await.unwrap();
    assert_eq!((refused.status, refused.body["code"].as_str()), (403, Some("step-up-required")));
    let unchanged = device.call("PUT", "/api/v1/settings", Some(settings)).await.unwrap();
    assert_eq!(unchanged.status, 200, "{unchanged:?}");
    // Revoked devices are out.
    let devices = c.call("GET", "/api/v1/devices", None).await.unwrap().body;
    conforms_list("Device", &devices);
    // A device gives up its own pairing without the password.
    let own = device.call("DELETE", &format!("/api/v1/devices/{}", answer.device_id), None).await.unwrap();
    assert_eq!((own.status, own.body["removed"].as_bool()), (200, Some(true)), "{own:?}");
    let after = device.call("GET", "/api/v1/info", None).await.unwrap();
    assert_eq!((after.status, after.body["code"].as_str()), (401, Some("auth-unknown-device")));
}

#[tokio::test(flavor = "multi_thread")]
async fn apps_learn_every_way_to_the_nas() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let ways = c.call("GET", "/api/v1/connection", None).await.unwrap().body;
    conforms("ConnectionInfo", &ways);
    assert_eq!(ways["internet"], "https://nas.example.com:5001", "DSM's own external address");
    assert!(!ways["local"].as_array().unwrap().contains(&ways["internet"]), "{ways}");
    // The user's own address wins, in one form; nonsense is refused.
    c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    let mut settings = c.call("GET", "/api/v1/settings", None).await.unwrap().body;
    for bad in ["http://nas.example.org", "nas.example.org/path", "user@nas.example.org"] {
        settings["internet_address"] = json!(bad);
        let r = c.call("PUT", "/api/v1/settings", Some(settings.clone())).await.unwrap();
        assert_eq!((r.status, r.body["message"].as_str()), (400, Some("error-internet-address")), "{bad}");
    }
    settings["internet_address"] = json!(" nas.example.org:8443/ ");
    let saved = c.call("PUT", "/api/v1/settings", Some(settings.clone())).await.unwrap();
    assert_eq!(saved.body["internet_address"], "https://nas.example.org:8443");
    let better = c.learn().await.unwrap().expect("new addresses");
    let all = better.saved().addresses;
    assert_eq!(all.last().map(String::as_str), Some("https://nas.example.org:8443"), "{all:?}");
    // The address in use stays one of them, before the internet.
    assert!(all.iter().position(|a| *a == mock.base()).is_some_and(|i| i + 1 < all.len()), "{all:?}");
    // Nothing new: nothing to store again.
    assert!(better.learn().await.unwrap().is_none());
    // Empty: no address from the internet, whatever DSM has.
    settings["internet_address"] = json!("");
    c.call("PUT", "/api/v1/settings", Some(settings)).await.unwrap();
    assert_eq!(c.call("GET", "/api/v1/connection", None).await.unwrap().body["internet"], Value::Null);
}

/// The NAS only nudges a device; the device fetches what is new.
#[tokio::test(flavor = "multi_thread")]
async fn devices_are_nudged_and_fetch_the_messages() {
    use ncm_agent::jobs::{self, Spec};
    use ncm_agent::push::Sent;
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    {
        let o = &mut mock.nas.lock().unwrap().observed;
        o.database = Some(ncm_api::DatabaseInfo { kind: "mysql".into(), ..Default::default() });
        o.eadir_in_webroot = 0;
    }
    let c = admin(&mock.base()).await;
    let key = || Arc::new(SoftwareKey::generate()) as Arc<dyn ncm_client::Signer>;
    let (phone, me) = c.enroll(ADMIN_PASSWORD, None, "Phone", key()).await.unwrap();
    let (tablet, _) = c.enroll(ADMIN_PASSWORD, None, "Tablet", key()).await.unwrap();
    let nudges = || mock.nudges.0.lock().unwrap().0.clone();
    let news = async |d: &Client, after: u64| d.call("GET", &format!("/api/v1/messages?after={after}"), None).await.unwrap().body;

    // Only a device has a place for messages, and only a token is one.
    assert_eq!(c.call("GET", "/api/v1/push", None).await.unwrap().status, 403);
    let info = phone.call("GET", "/api/v1/push", None).await.unwrap().body;
    conforms("PushInfo", &info);
    assert_eq!((info["active"].as_bool(), info["key"].as_str().map(str::len)), (Some(false), Some(87)));
    // Every device subscribes to the same key, and it stays.
    assert_eq!(tablet.call("GET", "/api/v1/push", None).await.unwrap().body["key"], info["key"]);
    for bad in ["", "https://evil.example.org/aaaaaaaaaaaaaaaa", "aaaaaaaaaaaaaaaaaaaaaaaa\nurl=x"] {
        assert_eq!(phone.call("PUT", "/api/v1/push", Some(json!({ "token": bad }))).await.unwrap().status, 400, "{bad}");
    }
    let token = "dGVzdC10b2tlbg:APA91bHexampleexample";
    let on = phone.call("PUT", "/api/v1/push", Some(json!({ "token": token }))).await.unwrap();
    assert_eq!((on.status, on.body["active"].as_bool()), (200, Some(true)), "{on:?}");
    let devices = c.call("GET", "/api/v1/devices", None).await.unwrap().body;
    conforms_list("Device", &devices);
    let shown: Vec<bool> = devices.as_array().unwrap().iter().map(|d| d["notifications"].as_bool().unwrap()).collect();
    assert_eq!(shown, [true, false]);

    // A test reaches the one that asked, and nobody else reads it.
    assert_eq!(phone.call("POST", "/api/v1/push/test", None).await.unwrap().status, 200);
    assert_eq!(nudges(), [token]);
    let list = news(&phone, 0).await;
    conforms_list("Message", &list);
    assert_eq!((list.as_array().unwrap().len(), list[0]["kind"].as_str()), (1, Some("test")));
    assert!(news(&tablet, 0).await.as_array().unwrap().is_empty());
    assert_eq!(tablet.call("POST", "/api/v1/push/test", None).await.unwrap().status, 409, "not switched on");
    // A check nudges too, but there is nothing to show.
    assert_eq!(phone.call("POST", "/api/v1/push/check", None).await.unwrap().status, 200);
    assert_eq!(nudges(), [token, token]);
    assert!(news(&phone, 1).await.as_array().unwrap().is_empty());
    assert_eq!(tablet.call("POST", "/api/v1/push/check", None).await.unwrap().status, 409);
    mock.nudges.0.lock().unwrap().0.pop();

    // A new problem of the regular check nudges once; the text is fetched.
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let regular = async || {
        let job = jobs::start(&mock.app, Spec::Drift, "system");
        assert_eq!(wait_job(&c, &job.id).await["state"], "done");
    };
    regular().await;
    regular().await;
    assert_eq!(nudges().len(), 1, "nothing new");
    mock.nas.lock().unwrap().observed.eadir_in_webroot = 3;
    regular().await;
    for _ in 0..100 {
        if nudges().len() == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(nudges().len(), 2);
    let list = news(&phone, 1).await;
    assert_eq!(
        (list[0]["kind"].as_str(), list[0]["count"].as_u64(), list[0]["id"].as_u64()),
        (Some("problems_found"), Some(1), Some(2)),
        "{list}"
    );
    // What was fetched is no news any more; nothing new, no second nudge.
    assert!(news(&phone, 2).await.as_array().unwrap().is_empty());
    regular().await;
    assert_eq!(nudges().len(), 2);

    // Without internet the NAS says so; a token that is gone is forgotten.
    mock.nudges.0.lock().unwrap().1 = Some(Sent::Failed);
    let r = phone.call("POST", "/api/v1/push/test", None).await.unwrap();
    assert_eq!((r.status, r.body["message"].as_str()), (502, Some("error-push-unreachable")));
    assert_eq!(phone.call("GET", "/api/v1/push", None).await.unwrap().body["active"], true);
    mock.nudges.0.lock().unwrap().1 = Some(Sent::Gone);
    assert_eq!(phone.call("POST", "/api/v1/push/test", None).await.unwrap().body["message"], "error-push-gone");
    assert_eq!(phone.call("GET", "/api/v1/push", None).await.unwrap().body["active"], false);

    // Switched off, and after the pairing ends, nobody is nudged.
    mock.nudges.0.lock().unwrap().1 = None;
    phone.call("PUT", "/api/v1/push", Some(json!({ "token": token }))).await.unwrap();
    let before = nudges().len();
    assert_eq!(phone.call("DELETE", "/api/v1/push", None).await.unwrap().body["active"], false);
    assert_eq!(phone.call("POST", "/api/v1/push/test", None).await.unwrap().status, 409);
    phone.call("PUT", "/api/v1/push", Some(json!({ "token": token }))).await.unwrap();
    assert_eq!(c.call("DELETE", &format!("/api/v1/devices/{}", me.device_id), None).await.unwrap().status, 200);
    ncm_agent::push::tell(&mock.app, ncm_api::MessageKind::BackupFailed, vec!["cloud.example.com".into()], 0);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(nudges().len(), before);
}

/// A Redis and a database of the user's own: left alone until asked, then
/// only the values asked for, with a preview, a password and undo.
#[tokio::test(flavor = "multi_thread")]
async fn own_services_take_values_on_request() {
    const COMPOSE: &str = "services:\n  cache:\n    image: redis:latest\n    command: redis-server --port 0 --requirepass geheim123\n  db:\n    image: mariadb:11.8\n";
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let own = |name: &str, problem: Option<&str>| {
        Some(ncm_api::OwnServiceInfo {
            container: name.into(),
            project: "stack".into(),
            file: "/volume1/docker/stack/compose.yaml".into(),
            problem: problem.map(str::to_string),
        })
    };
    {
        let mut nas = mock.nas.lock().unwrap();
        nas.own_compose = COMPOSE.into();
        let o = &mut nas.observed;
        o.system_config.insert("dbhost".into(), json!("localhost:/volume1/docker/stack/sockets/mysqld.sock"));
        o.system_config.insert("redis".into(), json!({ "host": "/volume1/docker/stack/sockets/redis.sock", "port": 0 }));
        o.system_config.insert("memcache.locking".into(), json!("\\OC\\Memcache\\Redis"));
        o.redis = Some(ncm_api::RedisInfo { maxmemory: Some(0), used_memory: Some(3 << 20), ..Default::default() });
        o.database = Some(ncm_api::DatabaseInfo {
            kind: "mysql".into(),
            version: Some("11.8.9-MariaDB".into()),
            variables: [("transaction_isolation", "REPEATABLE-READ"), ("innodb_buffer_pool_size", "134217728")]
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .into(),
            ..Default::default()
        });
        o.own_redis = own("", Some("own-problem-not-found"));
        o.own_database = own("my-db", Some("own-problem-differs"));
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let check = async || {
        let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
        assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
        c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body
    };
    let find = |d: &Value, name: &str| d["findings"].as_array().unwrap().iter().find(|f| f["id"] == name && f["severity"] != "ok").cloned();
    let detail = check().await;
    conforms("InstanceDetail", &detail);
    // No button without a reason.
    let f = find(&detail, "perf.redis_unlimited").expect("no limit");
    assert_eq!((f["fixable"].as_bool(), f["guide"]["note"].as_str()), (Some(false), Some("own-problem-not-found")), "{f}");
    // An update of the manager makes the findings anew, once.
    mock.nas.lock().unwrap().observed.own_redis = own("my-cache", None);
    assert!(ncm_agent::drift::renew(&mock.app));
    let again = async || c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body;
    assert_eq!(find(&again().await, "perf.redis_unlimited").unwrap()["fixable"], false, "this version looked already");
    mock.app.store.write(|s| s.instances.get_mut(&id).unwrap().checked_with = "0.6.11".into());
    assert!(ncm_agent::drift::renew(&mock.app));
    let detail = again().await;
    // Redis: the button next to the guide. The database: why it cannot.
    let f = find(&detail, "perf.redis_unlimited").expect("no limit");
    assert_eq!((f["fixable"].as_bool(), f["own_service"].as_str()), (Some(true), Some("my-cache")), "{f}");
    assert_eq!(f["guide"]["text"], "guide-redis-own");
    let f = find(&detail, "db.transaction_isolation").expect("isolation");
    assert_eq!((f["fixable"].as_bool(), f["guide"]["note"].as_str()), (Some(false), Some("own-problem-differs")), "{f}");

    // The preview: one change, no password, nothing done yet.
    let plan =
        c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({ "findings": ["perf.redis_unlimited"] }))).await.unwrap().body;
    let changes = plan["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{plan}");
    assert_eq!((changes[0]["title"].as_str(), changes[0]["args"]["container"].as_str()), (Some("change-own-redis"), Some("my-cache")));
    let diff = changes[0]["diff"].as_str().unwrap();
    assert!(diff.contains("--maxmemory ") && diff.contains("noeviction") && !diff.contains("geheim123"), "{diff}");
    assert_eq!(mock.nas.lock().unwrap().own_compose, COMPOSE);
    let apply =
        async |plan: &Value| c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({ "plan": plan["id"] }))).await.unwrap();
    assert_eq!(apply(&plan).await.status, 403, "needs the password");
    c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();

    // The file changed after the preview: nothing is written.
    mock.nas.lock().unwrap().own_compose.push_str("# mine\n");
    let job = apply(&plan).await.body;
    let done = wait_job(&c, job["id"].as_str().unwrap()).await;
    assert_eq!((done["state"].as_str(), done["error"]["message"].as_str()), (Some("failed"), Some("error-own-changed")), "{done}");
    mock.nas.lock().unwrap().own_compose = COMPOSE.into();

    let plan =
        c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({ "findings": ["perf.redis_unlimited"] }))).await.unwrap().body;
    let job = apply(&plan).await.body;
    assert_eq!(wait_job(&c, job["id"].as_str().unwrap()).await["state"], "done");
    let now = mock.nas.lock().unwrap().own_compose.clone();
    assert!(now.contains("--requirepass geheim123 --maxmemory ") && now.ends_with("  db:\n    image: mariadb:11.8\n"), "{now}");
    let detail = check().await;
    assert!(find(&detail, "perf.redis_unlimited").is_none());
    // Undo brings the file back.
    let job = c.call("POST", &format!("/api/v1/instances/{id}/restore"), Some(json!({ "backup": plan["id"] }))).await.unwrap();
    assert_eq!(job.status, 200, "{job:?}");
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    assert_eq!(mock.nas.lock().unwrap().own_compose, COMPOSE);

    // Nextcloud's own database checks: fast queries counted as slow, with a
    // button, and after the restart nothing of it is left.
    {
        let mut nas = mock.nas.lock().unwrap();
        nas.observed.own_database = own("my-db", None);
        let db = nas.observed.database.as_mut().unwrap();
        db.variables
            .extend([("log_queries_not_using_indexes", "ON"), ("slow_query_log", "OFF")].map(|(k, v)| (k.to_string(), v.to_string())));
        db.counters = [("Questions", 315_866), ("Slow_queries", 21_261), ("Uptime", 170_000), ("Handler_read_rnd_next", 7_492_844)]
            .map(|(k, v)| (k.to_string(), v))
            .into();
    }
    let detail = check().await;
    conforms("InstanceDetail", &detail);
    let advice = detail["observed"]["database"]["advice"].clone();
    assert_eq!((advice[0]["id"].as_str(), advice[0]["verdict"].as_str()), (Some("Slow_query_ratio"), Some("unindexed")), "{advice}");
    assert_eq!((advice[1]["verdict"].as_str(), advice.as_array().unwrap().len()), (Some("harmless"), 2));
    let f = find(&detail, "db.slow_log_noise").expect("without a log, too");
    assert_eq!((f["severity"].as_str(), f["own_service"].as_str()), (Some("warning"), Some("my-db")), "{f}");
    let body = json!({ "findings": ["db.slow_log_noise"] });
    let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(body)).await.unwrap().body;
    assert!(plan["changes"][0]["diff"].as_str().unwrap().contains("--log-queries-not-using-indexes=0"), "{plan}");
    // Switched off without a restart: the old count is named as such, once
    // enough queries came without slow ones among them.
    let count = |questions: u64| {
        let mut nas = mock.nas.lock().unwrap();
        let db = nas.observed.database.as_mut().unwrap();
        db.variables.insert("log_queries_not_using_indexes".into(), "OFF".into());
        db.counters.insert("Questions".into(), questions);
    };
    count(316_000);
    let detail = check().await;
    assert_eq!(detail["observed"]["database"]["advice"][0]["verdict"], "waiting");
    assert!(find(&detail, "db.slow_log_noise").is_none() && find(&detail, "db.slow_counter").is_none());
    count(330_000);
    let f = find(&check().await, "db.slow_counter").expect("an old count");
    assert_eq!(f["guide"]["snippets"][0]["text"], "sudo docker restart my-db", "{f}");
    mock.nas.lock().unwrap().observed.database.as_mut().unwrap().counters.clear();

    // The database, once the way is free: from the settings page, only the
    // value that is asked for.
    mock.nas.lock().unwrap().observed.own_database = own("my-db", None);
    let detail = check().await;
    let report = c.call("GET", &format!("/api/v1/instances/{id}/settings"), None).await.unwrap().body;
    conforms("SettingsReport", &report);
    assert_eq!((report["database_managed"].as_bool(), report["database_own"].as_str()), (Some(false), Some("my-db")));
    let mut profile = detail["profile"].clone();
    profile["database"]["buffer_pool_size"] = json!("1G");
    let body = json!({ "profile": profile, "areas": ["database"], "only": ["database.buffer_pool_size"] });
    let plan = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(body)).await.unwrap().body;
    let changes = plan["changes"].as_array().unwrap();
    assert_eq!((changes.len(), changes[0]["title"].as_str()), (1, Some("change-own-database")), "{plan}");
    assert_eq!(plan["maintenance"], true);
    let diff = changes[0]["diff"].as_str().unwrap();
    assert!(diff.contains("+    command: mariadbd --innodb-buffer-pool-size=1G") && !diff.contains("isolation"), "{diff}");
    // It does not start with them: told, and maintenance mode is over.
    mock.nas.lock().unwrap().own_start_fails = true;
    let job = apply(&plan).await.body;
    let done = wait_job(&c, job["id"].as_str().unwrap()).await;
    assert_eq!(done["error"]["message"], "error-own-reverted", "{done}");
    // Everything asked of the helper passes its own checks.
    for r in &mock.nas.lock().unwrap().requests {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signed_in_app_pairs_itself() {
    let mock = start(Options { require_otp: true, ..Options::default() }).await;
    let c = Client::sign_in(&mock.base(), None, ADMIN, ADMIN_PASSWORD, Some(OTP)).await.unwrap();
    let key: Arc<dyn ncm_client::Signer> = Arc::new(SoftwareKey::generate());
    // Without remote access nothing is paired, and the sign-in still works.
    assert!(matches!(c.enroll(ADMIN_PASSWORD, Some(OTP), "Laptop", key.clone()).await, Err(Error::Api { status: 403, .. })));
    mock.app.store.write(|s| s.settings.remote_access = true);
    assert!(c.enroll("wrong", Some(OTP), "Laptop", key.clone()).await.is_err());
    assert!(c.call("GET", "/api/v1/devices", None).await.unwrap().body.as_array().unwrap().is_empty());

    let (device, answer) = c.enroll(ADMIN_PASSWORD, Some(OTP), "Laptop", key.clone()).await.unwrap();
    assert_eq!(device.info().await.unwrap().session.mode, ncm_api::AuthMode::Device);
    let listed = device.call("GET", "/api/v1/devices", None).await.unwrap().body;
    assert_eq!((listed[0]["name"].as_str(), listed[0]["id"].as_str()), (Some("Laptop"), Some(answer.device_id.as_str())));
    // What is saved connects again without a password.
    let again = Client::device(&device.saved(), key).unwrap();
    assert_eq!(again.info().await.unwrap().session.user, ADMIN);
    // Disconnecting takes the pairing off the NAS.
    again.unpair().await.unwrap();
    assert!(c.call("GET", "/api/v1/devices", None).await.unwrap().body.as_array().unwrap().is_empty());
    assert_eq!(device.call("GET", "/api/v1/info", None).await.unwrap().status, 401);
    // A sign-in alone has no pairing to give up.
    c.unpair().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn replayed_requests_are_refused() {
    use base64::Engine;
    use p256::ecdsa::signature::Signer as _;
    use sha2::Digest;
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    let offer = c.call("POST", "/api/v1/devices/pairing", None).await.unwrap().body;
    let key = ncm_client::random_signing_key();
    let public = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(key.verifying_key().to_sec1_point(false).as_bytes());
    let window = reqwest_like(mock.base());
    let pair_body = json!({ "code": offer["code"], "name": "Raw", "public_key": public });
    let (status, paired) =
        window("POST", "/api/v1/pair", Some(pair_body), &[("x-ncm-client", "app"), ("content-type", "application/json")]).await;
    assert_eq!(status, 200, "{paired}");
    let device = paired["device_id"].as_str().unwrap().to_string();
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let nonce = "nonce-0123456789abcdef";
    let text = ncm_api::canonical_request("GET", "/api/v1/info", time, nonce, &hex::encode(sha2::Sha256::digest(b"")));
    let sig: p256::ecdsa::Signature = key.sign(text.as_bytes());
    let sig = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sig.to_bytes());
    let headers: Vec<(&'static str, &'static str)> = vec![
        ("x-ncm-client", "app"),
        ("x-ncm-device", Box::leak(device.into_boxed_str())),
        ("x-ncm-time", Box::leak(time.to_string().into_boxed_str())),
        ("x-ncm-nonce", nonce),
        ("x-ncm-signature", Box::leak(sig.into_boxed_str())),
    ];
    // Signed for the path without query: another query is refused.
    let (moved, body) = window("GET", "/api/v1/info?probe=1", None, &headers).await;
    assert_eq!((moved, body["code"].as_str()), (401, Some("auth-bad-signature")));
    let (first, _) = window("GET", "/api/v1/info", None, &headers).await;
    assert_eq!(first, 200);
    let (second, body) = window("GET", "/api/v1/info", None, &headers).await;
    assert_eq!((second, body["code"].as_str()), (401, Some("auth-replay")));
}

/// API fuzzing: random methods, paths and bodies against the real agent.
/// Nothing may crash the agent, answer with a server error, or skip the
/// sign-in; every error answer is a proper `ApiError`.
#[tokio::test(flavor = "multi_thread")]
async fn api_fuzzing() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    let anon = reqwest_like(mock.base());
    let paths = [
        "/api/v1/info",
        "/api/v1/templates",
        "/api/v1/validate",
        "/api/v1/instances",
        "/api/v1/instances/discover",
        "/api/v1/instances/x",
        "/api/v1/instances/x/check",
        "/api/v1/instances/x/adopt",
        "/api/v1/instances/x/profile",
        "/api/v1/instances/x/plan",
        "/api/v1/instances/x/apply",
        "/api/v1/instances/x/update",
        "/api/v1/instances/x/backups",
        "/api/v1/instances/x/restore",
        "/api/v1/install",
        "/api/v1/jobs",
        "/api/v1/jobs/x",
        "/api/v1/jobs/x/resume",
        "/api/v1/jobs/x/cancel",
        "/api/v1/audit",
        "/api/v1/devices",
        "/api/v1/devices/pairing",
        "/api/v1/devices/x",
        "/api/v1/pair",
        "/api/v1/auth/step-up",
        "/api/v1/settings",
        "/api/v1/helper",
        "/api/v1/helper/task",
        "/api/v1/diagnostics",
        "/api/v1/diagnostics/..%2f..%2fetc%2fpasswd",
        "/api/v1/drift",
        "/api/v1/nope",
    ];
    let bodies = [
        json!(null),
        json!({}),
        json!([]),
        json!("x"),
        json!(1e308),
        json!({ "plan": "../../etc/passwd" }),
        json!({ "findings": ["*"], "profile": { "paths": { "webroot": "/etc" } } }),
        json!({ "profile": { "hostname": "a b" }, "admin_user": "x;rm", "admin_password": "short" }),
        json!({ "password": "x".repeat(10_000) }),
        json!({ "code": "", "name": "\u{0}", "public_key": "" }),
        json!({ "remote_access": true, "drift_check_hours": 99999, "device_lifetime_days": 0 }),
        json!({ "backup": "../x" }),
        json!({ "target_major": -1, "backup_database": "yes" }),
    ];
    let mut seed: u64 = 0x5eed;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..600 {
        let method = ["GET", "POST", "PUT", "DELETE"][(next() % 4) as usize];
        let path = paths[(next() % paths.len() as u64) as usize];
        let body = bodies[(next() % bodies.len() as u64) as usize].clone();
        let answer = c.call(method, path, Some(body.clone())).await.expect("transport");
        assert!(answer.status < 500 || answer.status == 503, "{method} {path} {body} -> {answer:?}");
        if answer.status >= 400 {
            assert!(answer.body.is_object(), "{method} {path} -> {answer:?}");
            conforms("ApiError", &answer.body);
        }
        // Without a session nothing but pairing and the document is open.
        let (status, _) = anon(method, path, Some(body), &[("x-ncm-client", "app"), ("content-type", "application/json")]).await;
        if path != "/api/v1/pair" && path != "/api/v1/openapi.json" {
            assert!(status == 401 || status == 404 || status == 405, "{method} {path} without sign-in -> {status}");
        }
    }
    // Nothing reached the helper that its own checks refuse.
    for r in mock.nas.lock().unwrap().requests.iter() {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
    }
}

/// Newer images for the database and Redis: up to what Nextcloud
/// recommends, with a preview and the password, a backup before a MariaDB
/// upgrade, and in one step with "Update Nextcloud".
#[tokio::test(flavor = "multi_thread")]
async fn service_images_stay_within_the_recommendation() {
    use ncm_core::images::HubTag;
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let tags = |list: &[(&str, &str)]| list.iter().map(|(n, d)| HubTag { name: (*n).into(), digest: (*d).into() }).collect::<Vec<_>>();
    {
        let mut nas = mock.nas.lock().unwrap();
        nas.hub.insert(
            "mariadb".into(),
            tags(&[
                ("latest", "d13"),
                ("13.1.2", "d13"),
                ("12.3", "d12"),
                ("12.3.4", "d12"),
                ("11.8", "d118"),
                ("11.8.10", "d118"),
                ("11.8.9", "d1189"),
            ]),
        );
        nas.hub.insert("redis".into(), tags(&[("latest", "r812"), ("8.12.2", "r812"), ("8.2.1", "r821")]));
        nas.image_versions.extend(
            [("mariadb:11.8.10", "11.8.10"), ("mariadb:12.3", "12.3.4"), ("redis:latest", "8.12.2")].map(|(k, v)| (k.into(), v.into())),
        );
        let o = &mut nas.observed;
        o.system_config.insert("dbhost".into(), json!("localhost:/volume1/docker/stack/sockets/mysqld.sock"));
        o.system_config.insert("redis".into(), json!({ "host": "/volume1/docker/stack/sockets/redis.sock", "port": 0 }));
        o.database = Some(ncm_api::DatabaseInfo { kind: "mysql".into(), version: Some("11.8.9-MariaDB".into()), ..Default::default() });
        o.redis = Some(ncm_api::RedisInfo { version: Some("8.2.1".into()), ..Default::default() });
        let image = |service, container: &str, image: &str| ncm_api::ServiceImage {
            service,
            container: container.into(),
            image: image.into(),
            managed: false,
            auto_upgrade: true,
            problem: None,
        };
        o.service_images = vec![
            image(ncm_api::ServiceKind::Database, "my-db", "mariadb:11.8.9"),
            image(ncm_api::ServiceKind::Cache, "my-cache", "redis:latest"),
        ];
        // The database does not answer for a moment: said, not hidden.
        o.database_error = Some("PDOException".into());
    }
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/adopt"), None).await.unwrap().status, 200);
    let check = async || {
        let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
        assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
        c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body
    };
    let find = |d: &Value, name: &str| d["findings"].as_array().unwrap().iter().find(|f| f["id"] == name && f["severity"] != "ok").cloned();
    let detail = check().await;
    conforms("InstanceDetail", &detail);
    assert_eq!(find(&detail, "db.unreachable").expect("said")["current"], "PDOException");
    mock.nas.lock().unwrap().observed.database_error = None;
    let detail = check().await;
    assert!(find(&detail, "db.unreachable").is_none());
    // MariaDB within 11.8, as Nextcloud 35 recommends; Redis as its tag goes.
    let db = find(&detail, "upd.database_image").expect("database");
    assert_eq!(
        (db["current"].as_str(), db["wanted"].as_str(), db["fixable"].as_bool()),
        (Some("11.8.9"), Some("11.8.10"), Some(true)),
        "{db}"
    );
    assert_eq!(find(&detail, "upd.cache_image").expect("redis")["wanted"], "8.12.2");
    // Docker Hub is asked once for both checks, not each time.
    let asked = || mock.nas.lock().unwrap().requests.iter().filter(|r| matches!(r, ncm_core::protocol::Request::ImageTags { .. })).count();
    assert_eq!(asked(), 2);

    let plan =
        c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({ "findings": ["upd.database_image"] }))).await.unwrap().body;
    let changes = plan["changes"].as_array().unwrap();
    assert_eq!(
        (changes.len(), changes[0]["title"].as_str(), changes[0]["args"]["to"].as_str()),
        (1, Some("change-service-image"), Some("11.8.10")),
        "{plan}"
    );
    assert_eq!(plan["maintenance"], true);
    // Asking for everything leaves images alone.
    let all = c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({ "findings": [] }))).await.unwrap().body;
    assert!(!all["changes"].as_array().unwrap().iter().any(|x| x["title"] == "change-service-image"), "{all}");
    c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap();
    let job = c.call("POST", &format!("/api/v1/instances/{id}/apply"), Some(json!({ "plan": plan["id"] }))).await.unwrap().body;
    assert_eq!(wait_job(&c, job["id"].as_str().unwrap()).await["state"], "done");
    let detail = check().await;
    assert!(find(&detail, "upd.database_image").is_none());

    // Nextcloud 36 recommends MariaDB 12.3: a backup first, and without
    // automatic upgrades of its files the reason instead of a button.
    mock.nas.lock().unwrap().observed.nextcloud_version = Some("36.0.1".into());
    mock.app.store.write(|s| s.image_tags.clear());
    let detail = check().await;
    assert_eq!(find(&detail, "upd.database_image").expect("major")["wanted"], "12.3.4");
    let plan =
        c.call("POST", &format!("/api/v1/instances/{id}/plan"), Some(json!({ "findings": ["upd.database_image"] }))).await.unwrap().body;
    let titles: Vec<&str> = plan["changes"].as_array().unwrap().iter().filter_map(|x| x["title"].as_str()).collect();
    assert_eq!(titles, ["change-service-backup", "change-service-image"], "{plan}");
    mock.nas.lock().unwrap().observed.service_images[0].auto_upgrade = false;
    let f = find(&check().await, "upd.database_image").unwrap();
    assert_eq!((f["fixable"].as_bool(), f["guide"]["note"].as_str()), (Some(false), Some("service-problem-auto-upgrade")), "{f}");

    // With "Update Nextcloud": what is left (Redis) comes along.
    let info = c.call("GET", &format!("/api/v1/instances/{id}/update"), None).await.unwrap().body;
    conforms("UpdateInfo", &info);
    let services: Vec<&str> = info["services"].as_array().unwrap().iter().filter_map(|s| s["container"].as_str()).collect();
    assert_eq!(services, ["my-db", "my-cache"], "{info}");
    let body = json!({ "target_major": null, "backup_database": true, "services": true });
    let job = c.call("POST", &format!("/api/v1/instances/{id}/update"), Some(body)).await.unwrap().body;
    let done = wait_job(&c, job["id"].as_str().unwrap()).await;
    let steps: Vec<&str> = done["steps"].as_array().unwrap().iter().filter_map(|s| s["key"].as_str()).collect();
    assert_eq!(&steps[..3], ["step-maintenance-on", "step-backup-database", "change-service-image"], "{done}");
    assert_eq!(mock.nas.lock().unwrap().observed.redis.as_ref().unwrap().version.as_deref(), Some("8.12.2"));
    for r in &mock.nas.lock().unwrap().requests {
        ncm_core::protocol::precheck(r).unwrap_or_else(|e| panic!("{e}: {r:?}"));
    }
}

/// Log messages say when and what; marked as done they are gone until the
/// same comes again.
#[tokio::test(flavor = "multi_thread")]
async fn log_messages_can_be_marked_as_done() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let now = ncm_core::now();
    let group = |key: &str, last: u64, site: &str, old: bool| ncm_api::LogGroup {
        source: "nginx".into(),
        kind: String::new(),
        level: "error".into(),
        sample: format!("something odd {key}"),
        count: 408,
        first: Some(last - 100),
        last: Some(last),
        day: 3,
        harmless: false,
        key: key.into(),
        site: site.into(),
        old,
    };
    mock.nas.lock().unwrap().log = vec![
        group("aa", now - 60, "own", false),
        group("bb", now - 60, "", false),
        group("cc", now - 60, "other", false),
        group("dd", now - 900_000, "", true),
    ];
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    let detail = async || c.call("GET", &format!("/api/v1/instances/{id}"), None).await.unwrap().body;
    let check = async || {
        let job = c.call("POST", &format!("/api/v1/instances/{id}/check"), None).await.unwrap();
        assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    };
    let keys = |d: &Value| -> Vec<String> {
        let list = d["findings"].as_array().unwrap().iter().filter(|f| f["id"] == "logs.errors");
        list.map(|f| f["args"]["key"].as_str().unwrap().to_string()).collect()
    };
    let mark =
        async |body: Value| assert_eq!(c.call("POST", &format!("/api/v1/instances/{id}/logs/seen"), Some(body)).await.unwrap().status, 200);
    check().await;
    let d = detail().await;
    conforms("InstanceDetail", &d);
    // Another website and what is over a week old are only listed.
    assert_eq!(keys(&d), ["aa", "bb"]);
    assert_eq!(d["observed"]["log"]["groups"].as_array().unwrap().len(), 4);
    let f = d["findings"].as_array().unwrap().iter().find(|f| f["args"]["key"] == "aa").unwrap();
    assert_eq!((f["args"]["last"].as_str(), f["args"]["day"].as_str()), (Some((now - 60).to_string().as_str()), Some("3")), "{f}");

    mark(json!({ "key": "aa", "seen": true })).await;
    assert_eq!(keys(&detail().await), ["bb"], "at once");
    check().await;
    assert_eq!(keys(&detail().await), ["bb"], "and after a check");
    // The same message again.
    mock.nas.lock().unwrap().log[0].last = Some(now + 500);
    check().await;
    assert_eq!(keys(&detail().await).len(), 2);
    mark(json!({ "seen": true })).await;
    let d = detail().await;
    assert_eq!(
        (keys(&d).len(), d["observed"]["log"]["groups"].as_array().unwrap().len(), d["observed"]["log"]["hidden"].as_u64()),
        (0, 0, Some(4))
    );
    mark(json!({ "seen": false })).await;
    check().await;
    assert_eq!(keys(&detail().await).len(), 2);
}

/// The log viewer shows entries masked, needs the password for names, and
/// empties Nextcloud's log after a copy that can be read and deleted.
#[tokio::test(flavor = "multi_thread")]
async fn the_log_is_read_copied_and_emptied() {
    let mock = start(Options::default()).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let entry = |n: u32| {
        json!({ "level": n % 4, "time": "2026-12-10T10:00:00+00:00", "user": "alice", "remoteAddr": "203.0.113.9", "app": "files",
                "method": "GET", "url": "/remote.php/dav/files/alice/a.txt", "message": format!("entry {n}") })
        .to_string()
    };
    mock.nas.lock().unwrap().log_files.insert("nextcloud.log".into(), (0..150).map(entry).collect());
    let c = admin(&mock.base()).await;
    let job = c.call("POST", "/api/v1/instances/discover", None).await.unwrap();
    assert_eq!(wait_job(&c, job.body["id"].as_str().unwrap()).await["state"], "done");
    let id = c.call("GET", "/api/v1/instances", None).await.unwrap().body[0]["id"].as_str().unwrap().to_string();
    let call = async |method: &str, path: &str, body: Option<Value>| {
        c.call(method, &format!("/api/v1/instances/{id}/logs/{path}"), body).await.unwrap()
    };

    let files = call("GET", "files", None).await.body;
    conforms("LogFiles", &files);
    assert_eq!(files["files"][0]["id"], "nextcloud");
    let page = call("POST", "read", Some(json!({ "file": "nextcloud" }))).await.body;
    conforms("LogPage", &page);
    assert_eq!((page["entries"].as_array().unwrap().len(), page["entries"][0]["message"].as_str()), (100, Some("entry 149")));
    assert!(!page.to_string().contains("alice") && !page.to_string().contains("203.0.113.9"), "masked");
    let older = call("POST", "read", Some(json!({ "file": "nextcloud", "before": page["next"] }))).await.body;
    assert_eq!((older["entries"].as_array().unwrap().len(), &older["next"]), (50, &Value::Null));
    assert_eq!(older["entries"][0]["message"], "entry 49");
    for bad in [json!({ "file": "/etc/passwd" }), json!({ "file": "copy:../config.php" }), json!({ "file": "nextcloud", "level": 9 })] {
        assert_eq!(call("POST", "read", Some(bad)).await.status, 400);
    }

    // Names, emptying and deleting need the password.
    let names = json!({ "file": "nextcloud", "names": true });
    assert_eq!(call("POST", "read", Some(names.clone())).await.status, 403);
    assert_eq!(call("POST", "clear", Some(json!({ "backup": true }))).await.status, 403);
    assert_eq!(call("DELETE", "copies/nextcloud.log-1766000000.gz", None).await.status, 403);
    assert_eq!(c.call("POST", "/api/v1/auth/step-up", Some(json!({ "password": ADMIN_PASSWORD }))).await.unwrap().status, 200);
    assert!(call("POST", "read", Some(names)).await.body.to_string().contains("alice"));

    let job = call("POST", "clear", Some(json!({ "backup": true }))).await;
    let done = wait_job(&c, job.body["id"].as_str().unwrap()).await;
    assert_eq!((done["state"].as_str(), done["result"]["copy"].as_str()), (Some("done"), Some("nextcloud.log-1766000000.gz")));
    let page = call("POST", "read", Some(json!({ "file": "nextcloud" }))).await.body;
    assert_eq!(page["entries"], json!([]));
    let copy =
        call("POST", "read", Some(json!({ "file": "copy:nextcloud.log-1766000000.gz", "search": "entry 14", "level": 3 }))).await.body;
    assert_eq!(copy["entries"].as_array().unwrap().len(), 2, "143 and 147: {copy}");
    assert_eq!(call("DELETE", "copies/nextcloud.log-1766000000.gz", None).await.status, 200);
    let gone = call("DELETE", "copies/nextcloud.log-1766000000.gz", None).await;
    assert_eq!(gone.body["message"], "error-log-missing");
    assert_eq!(call("DELETE", "copies/..%2Fconfig.php", None).await.status, 400);
}

/// The apps find the manager under either package name, without being told.
#[tokio::test(flavor = "multi_thread")]
async fn apps_reach_the_package_of_synocommunity() {
    let mock = start(Options { community: true, ..Options::default() }).await;
    mock.app.store.write(|s| s.settings.remote_access = true);
    let c = admin(&mock.base()).await;
    assert_eq!(c.call("GET", "/api/v1/info", None).await.unwrap().status, 200);
    // An error of the manager is an answer as well: no second try elsewhere.
    assert_eq!(c.call("GET", "/api/v1/nothing", None).await.unwrap().status, 404);
}

/// An installation that belongs to another package is named as such.
#[test]
fn an_installation_of_another_account_has_its_own_message() {
    let e = ncm_agent::helper_client::HelperError::Failed { code: "owner-not-http".into(), log: String::new() };
    assert_eq!(ncm_agent::engine::helper_error(&e).message, "error-owner-not-http");
}
