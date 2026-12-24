//! The HTTP/JSON API on the agent's Unix socket.
//!
//! Only processes of the package account reach the socket (checked with
//! `SO_PEERCRED`): the DSM gateway (`api.cgi`), which has already checked
//! the DSM session, and nothing else. Paired devices are checked here by
//! their signature.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use ncm_api::{
    ApiError, ApplyRequest, AuditEntry, AuthMode, Device, HelperState, HelperStatus, HelperTask, Info, InstallRequest, InstanceDetail,
    PairAnswer, PairRequest, PlanRequest, Profile, PushInfo, PushRequest, SessionInfo, Settings, StepUpAnswer, StepUpRequest,
    UpdateRequest, Validation, headers as h,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::app::App;
use crate::auth::{AuthError, Caller, SignedRequest, verify_device};
use crate::jobs::{self, Spec};
use crate::state::{StoredDevice, audit, audit_tail};

/// Headers the DSM gateway sets after checking the session.
pub mod gateway {
    pub const USER: &str = "x-ncm-gw-user";
    pub const ADMIN: &str = "x-ncm-gw-admin";
    pub const REMOTE: &str = "x-ncm-gw-remote";
    pub const LANG: &str = "x-ncm-gw-lang";
    pub const URL: &str = "x-ncm-gw-url";
}

/// Longest pairing of another NAS for a move (seven days).
pub const MOVE_DEVICE_SECONDS: u64 = 7 * 86400;

/// Largest request body.
pub const MAX_BODY: usize = 1 << 20;

pub struct Failure(StatusCode, ApiError);

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}

impl From<ApiError> for Failure {
    fn from(e: ApiError) -> Self {
        let status = match e.code.as_str() {
            "not-found" | "plan-missing" | "job-missing" => StatusCode::NOT_FOUND,
            "step-up-required" => StatusCode::FORBIDDEN,
            "invalid-profile" | "invalid" | "hostname-missing" | "not-adopted" | "not-checked" | "no-profile" | "plan-expired"
            | "aio-read-only" => StatusCode::BAD_REQUEST,
            "busy" => StatusCode::CONFLICT,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self(status, e)
    }
}

type R<T> = Result<Json<T>, Failure>;

fn fail(status: StatusCode, code: &str) -> Failure {
    Failure(status, ApiError::new(code, &format!("error-{code}")))
}

/// The router with all routes.
pub fn router(app: Arc<App>) -> Router {
    let api = Router::new()
        .route("/api/v1/info", get(info))
        .route("/api/v1/templates", get(templates))
        .route("/api/v1/validate", post(validate))
        .route("/api/v1/instances", get(instances))
        .route("/api/v1/instances/discover", post(discover))
        .route("/api/v1/instances/{id}", get(instance))
        .route("/api/v1/instances/{id}/check", post(check))
        .route("/api/v1/instances/{id}/adopt", post(adopt))
        .route("/api/v1/instances/{id}/keep", post(keep))
        .route("/api/v1/instances/{id}/logs/seen", post(logs_seen))
        .route("/api/v1/instances/{id}/logs/files", get(log_files))
        .route("/api/v1/instances/{id}/logs/read", post(log_read))
        .route("/api/v1/instances/{id}/logs/clear", post(log_clear))
        .route("/api/v1/instances/{id}/logs/copies/{name}", axum::routing::delete(log_delete))
        .route("/api/v1/instances/{id}/profile", get(get_profile).put(put_profile))
        .route("/api/v1/instances/{id}/settings", get(instance_settings))
        .route("/api/v1/instances/{id}/plan", post(plan))
        .route("/api/v1/instances/{id}/apply", post(apply))
        .route("/api/v1/instances/{id}/update", get(update_info).post(update))
        .route("/api/v1/instances/{id}/backups", get(backups))
        .route("/api/v1/instances/{id}/restore", post(restore))
        .route("/api/v1/instances/{id}/move-packages", get(move_packages).post(move_export))
        .route("/api/v1/instances/{id}/move-packages/{name}", axum::routing::delete(move_package_delete))
        .route("/api/v1/instances/{id}/move-back", post(move_back))
        .route("/api/v1/instances/{id}/move-discard", post(move_discard))
        .route("/api/v1/instances/{id}/backup-plan", get(backup_plan).put(backup_plan_put).delete(backup_plan_delete))
        .route("/api/v1/instances/{id}/backup-plan/run", post(backup_plan_run))
        .route("/api/v1/move/key", post(move_key))
        .route("/api/v1/move/unfinished", get(move_unfinished))
        .route("/api/v1/move/unfinished/discard", post(move_unfinished_discard))
        .route("/api/v1/instances/{id}/move-packages/{name}/files/{file}", get(move_package_file))
        .route("/api/v1/move/passphrase", post(move_passphrase))
        .route("/api/v1/move/inspect", post(move_inspect))
        .route("/api/v1/move/import", post(move_import))
        .route("/api/v1/move/received", get(move_received))
        .route("/api/v1/move/sources", get(move_sources).post(move_source_add))
        .route("/api/v1/move/sources/{id}", axum::routing::delete(move_source_remove))
        .route("/api/v1/move/sources/{id}/instances", get(move_source_instances))
        .route("/api/v1/move/sources/{id}/instances/{inst}/move-packages", get(move_source_packages).post(move_source_export))
        .route("/api/v1/move/sources/{id}/step-up", post(move_source_step_up))
        .route("/api/v1/move/sources/{id}/jobs/{job}", get(move_source_job))
        .route("/api/v1/move/sources/{id}/fetch", post(move_source_fetch))
        .route("/api/v1/install", post(install))
        .route("/api/v1/jobs", get(job_list))
        .route("/api/v1/jobs/{id}", get(job))
        .route("/api/v1/jobs/{id}/resume", post(job_resume))
        .route("/api/v1/jobs/{id}/cancel", post(job_cancel))
        .route("/api/v1/audit", get(audit_list))
        .route("/api/v1/devices", get(devices))
        .route("/api/v1/devices/pairing", post(pairing))
        .route("/api/v1/connection", get(connection))
        .route("/api/v1/push", get(push_info).put(push_on).delete(push_off))
        .route("/api/v1/push/test", post(push_test))
        .route("/api/v1/push/check", post(push_check))
        .route("/api/v1/messages", get(messages))
        .route("/api/v1/devices/{id}", axum::routing::delete(revoke))
        .route("/api/v1/auth/step-up", post(step_up))
        .route("/api/v1/settings", get(settings).put(put_settings))
        .route("/api/v1/helper", get(helper_status_route))
        .route("/api/v1/helper/task", get(helper_task))
        .route("/api/v1/helper/restart", post(helper_restart))
        .route("/api/v1/redis", get(redis_sources))
        .route("/api/v1/redis/password", axum::routing::put(redis_password))
        .route("/api/v1/package-sources/synocommunity", post(add_synocommunity))
        .route("/api/v1/diagnostics", get(reports).post(diagnostics))
        .route("/api/v1/diagnostics/{file}", get(report_file))
        .route("/api/v1/drift", get(drift).post(drift_now))
        .fallback(|| async { fail(StatusCode::NOT_FOUND, "not-found") })
        .method_not_allowed_fallback(|| async { fail(StatusCode::METHOD_NOT_ALLOWED, "method-not-allowed") })
        .layer(middleware::from_fn_with_state(Arc::clone(&app), authenticate));
    Router::new()
        .route("/api/v1/pair", post(pair).fallback(method_not_allowed))
        .route("/api/v1/openapi.json", get(openapi).fallback(method_not_allowed))
        .merge(api)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::map_response(api_errors))
        .with_state(app)
}

async fn method_not_allowed() -> Failure {
    fail(StatusCode::METHOD_NOT_ALLOWED, "method-not-allowed")
}

/// Every error leaves the agent as an `ApiError`, including the plain-text
/// answers axum gives for unreadable JSON or unknown methods.
async fn api_errors(response: Response) -> Response {
    let status = response.status();
    let is_json =
        response.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("application/json"));
    if status.as_u16() < 400 || is_json {
        return response;
    }
    let code = match status {
        StatusCode::NOT_FOUND => "not-found",
        StatusCode::METHOD_NOT_ALLOWED => "method-not-allowed",
        StatusCode::PAYLOAD_TOO_LARGE => "too-large",
        StatusCode::UNSUPPORTED_MEDIA_TYPE | StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => "invalid",
        s if s.is_server_error() => "internal",
        _ => "invalid",
    };
    fail(status, code).into_response()
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok()).filter(|s| !s.is_empty())
}

/// Finds the caller: a paired device by its signature, else the DSM session
/// the gateway confirmed. Unknown callers get 401.
async fn authenticate(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, MAX_BODY).await else {
        return fail(StatusCode::PAYLOAD_TOO_LARGE, "too-large").into_response();
    };
    let headers = &parts.headers;
    let now = ncm_core::now();
    let from = header_str(headers, gateway::REMOTE).unwrap_or("local").to_string();
    let language = header_str(headers, gateway::LANG).unwrap_or("en").chars().take(8).collect::<String>();
    let remote_access = app.store.read(|s| s.settings.remote_access);
    let caller = if let Some(device) = header_str(headers, h::DEVICE) {
        if !remote_access {
            return fail(StatusCode::FORBIDDEN, AuthError::RemoteOff.code()).into_response();
        }
        let signed = SignedRequest {
            device,
            time: header_str(headers, h::TIME).and_then(|t| t.parse().ok()).unwrap_or(0),
            nonce: header_str(headers, h::NONCE).unwrap_or_default(),
            signature: header_str(headers, h::SIGNATURE).unwrap_or_default(),
            method: parts.method.as_str(),
            // Path with query: `?deep=true` and the like are signed too.
            path: parts.uri.path_and_query().map_or_else(|| parts.uri.path(), axum::http::uri::PathAndQuery::as_str),
            body: &bytes,
        };
        let verified = {
            let store = app.devices.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            verify_device(&store, &signed, now)
        };
        match verified {
            Ok(d) => {
                if !app.nonces.fresh(device, signed.nonce, now) {
                    return fail(StatusCode::UNAUTHORIZED, AuthError::Replay.code()).into_response();
                }
                touch_device(&app, &d, now);
                Caller {
                    user: d.device.user.clone(),
                    mode: AuthMode::Device,
                    key: format!("device:{}", d.device.id),
                    device_name: Some(d.device.name.clone()),
                    from,
                    language,
                }
            }
            Err(e) => {
                app.attempts.fail(&format!("addr:{from}"), now);
                return fail(StatusCode::UNAUTHORIZED, e.code()).into_response();
            }
        }
    } else if let (Some(user), Some("1")) = (header_str(headers, gateway::USER), header_str(headers, gateway::ADMIN)) {
        if header_str(headers, h::CLIENT) == Some("app") && !remote_access {
            return fail(StatusCode::FORBIDDEN, AuthError::RemoteOff.code()).into_response();
        }
        Caller { user: user.to_string(), mode: AuthMode::DsmSession, key: format!("dsm:{user}"), device_name: None, from, language }
    } else {
        return fail(StatusCode::UNAUTHORIZED, AuthError::Missing.code()).into_response();
    };
    if !app.rate.allow(&caller.key) {
        return fail(StatusCode::TOO_MANY_REQUESTS, "rate-limited").into_response();
    }
    if let Some(url) = header_str(headers, gateway::URL)
        && url.starts_with("https://")
        && url.len() < 300
    {
        *app.public_url.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = url.to_string();
    }
    let mut request = Request::from_parts(parts, Body::from(bytes));
    request.extensions_mut().insert(caller);
    next.run(request).await
}

/// Devices stay valid while they are used.
fn touch_device(app: &App, d: &StoredDevice, now: u64) {
    if d.device.last_used.is_some_and(|t| t + 3600 > now) {
        return;
    }
    let lifetime = u64::from(app.store.read(|s| s.settings.device_lifetime_days)) * 86400;
    let mut store = app.devices.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(x) = store.devices.iter_mut().find(|x| x.device.id == d.device.id) {
        x.device.last_used = Some(now);
        x.device.expires_at = x.expires_latest.map_or(now + lifetime, |latest| latest.min(now + lifetime));
    }
    let _ = store.save(&app.paths.devices());
}

fn record(app: &App, caller: &Caller, action: &str, target: &str, result: &str) {
    audit(
        &app.paths,
        &AuditEntry {
            time: ncm_core::now(),
            user: caller.user.clone(),
            via: caller.via(),
            from: caller.from.clone(),
            action: action.into(),
            target: target.into(),
            result: result.into(),
        },
    );
}

fn require_step_up(app: &App, caller: &Caller) -> Result<(), Failure> {
    if app.step_ups.valid(&caller.key, ncm_core::now()) {
        Ok(())
    } else {
        Err(Failure(StatusCode::FORBIDDEN, ApiError::new("step-up-required", "error-step-up-required")))
    }
}

fn busy(app: &App) -> bool {
    app.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).values().any(|j| {
        !j.state.finished() && j.state != ncm_api::JobState::Paused && matches!(j.kind.as_str(), "apply" | "update" | "install" | "restore")
    })
}

fn start(app: &Arc<App>, caller: &Caller, spec: Spec, action: &str, target: &str) -> R<ncm_api::Job> {
    if matches!(spec, Spec::Apply { .. } | Spec::Update { .. } | Spec::Install { .. } | Spec::Restore { .. }) && busy(app) {
        return Err(fail(StatusCode::CONFLICT, "busy"));
    }
    let job = jobs::start(app, spec, &caller.user);
    record(app, caller, action, target, &format!("job {}", job.id));
    Ok(Json(job))
}

// ------------------------------------------------------------------ info

pub fn helper_status(app: &App) -> HelperStatus {
    let task = crate::task_script::read_state();
    let by_package = crate::state::COMMUNITY;
    let ping = app.helper.call(&ncm_core::protocol::Request::Ping, std::time::Duration::from_secs(5));
    match (ping, task) {
        (Ok(v), t) => HelperStatus {
            // A task script older than this package lacks its checks: the
            // admin confirms the helper once more, which stores the new one.
            state: if !by_package && t.as_ref().is_some_and(|t| t.script < crate::task_script::SCRIPT_VERSION)
                || v.get("task").and_then(Value::as_bool) == Some(false)
            {
                HelperState::NeedsApproval
            } else {
                HelperState::Ready
            },
            version: v.get("version").and_then(Value::as_str).map(str::to_string),
            last_seen: t.map(|t| t.time).or(Some(ncm_core::now())),
            by_package,
        },
        (Err(_), Some(t)) if t.state == "needs_approval" => {
            HelperStatus { state: HelperState::NeedsApproval, version: None, last_seen: Some(t.time), by_package }
        }
        (Err(_), Some(t)) => HelperStatus { state: HelperState::NotRunning, version: None, last_seen: Some(t.time), by_package },
        (Err(_), None) => HelperStatus { state: HelperState::Missing, version: None, last_seen: None, by_package },
    }
}

async fn info(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<Info> {
    let app1 = Arc::clone(&app);
    let helper =
        tokio::task::spawn_blocking(move || helper_status(&app1)).await.map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    let (settings, system) = app.store.read(|s| (s.settings.clone(), s.system.clone()));
    let system = if system.memory_mb == 0 && helper.state == HelperState::Ready {
        // The page waits for this answer: facts that take longer are stored
        // when they arrive and are there for the next request.
        let app2 = Arc::clone(&app);
        let facts = tokio::task::spawn_blocking(move || crate::engine::facts(&app2));
        match tokio::time::timeout(std::time::Duration::from_secs(5), facts).await {
            Ok(Ok(f)) => f,
            _ => system,
        }
    } else {
        system
    };
    Ok(Json(Info {
        version: env!("CARGO_PKG_VERSION").into(),
        api_version: ncm_api::API_VERSION,
        api_minor: ncm_api::API_MINOR,
        helper,
        session: SessionInfo {
            user: caller.user.clone(),
            mode: caller.mode,
            step_up_until: app.step_ups.until(&caller.key),
            language: caller.language.clone(),
        },
        settings,
        system,
    }))
}

async fn templates(State(app): State<Arc<App>>) -> R<Vec<ncm_api::TemplateInfo>> {
    let facts = app.store.read(|s| s.system.clone());
    Ok(Json(ncm_core::templates::all(&facts)))
}

#[derive(serde::Deserialize)]
struct ValidateQuery {
    /// The installation the profile is a new target for.
    instance: Option<String>,
}

async fn validate(State(app): State<Arc<App>>, Query(q): Query<ValidateQuery>, Json(profile): Json<Profile>) -> R<Validation> {
    let (facts, stored) =
        app.store.read(|s| (s.system.clone(), q.instance.and_then(|id| s.instances.get(&id).and_then(|r| r.profile.clone()))));
    Ok(Json(target_validation(&profile, stored.as_ref(), &facts)))
}

/// The checks of a new target. What the installation had when it was taken
/// over may be wrong too, but it must not stop every other change: only
/// problems the stored target does not have already count as errors.
pub fn target_validation(profile: &Profile, stored: Option<&Profile>, facts: &ncm_api::SystemFacts) -> Validation {
    let mut v = full_validation(profile, facts);
    if v.ok {
        return v;
    }
    let known = stored.map(|p| full_validation(p, facts).issues).unwrap_or_default();
    for issue in v.issues.iter_mut().filter(|i| i.severity == ncm_api::Severity::Critical) {
        if known.contains(issue) {
            issue.severity = ncm_api::Severity::Warning;
        }
    }
    v.ok = v.issues.iter().all(|i| i.severity != ncm_api::Severity::Critical);
    v
}

/// The profile checks plus what only the NAS can tell: whether the time
/// zones exist in its time zone files.
pub fn full_validation(profile: &Profile, facts: &ncm_api::SystemFacts) -> Validation {
    let mut v = ncm_core::validate::validate(profile, facts);
    // Web Station loads DSM's zone after every PHP profile: PHP-FPM always
    // runs in DSM's zone. Another zone with the same rules is fine.
    if !profile.php.timezone.is_empty() && !facts.timezone.is_empty() && crate::zones::exists(&profile.php.timezone) {
        let zf = crate::zones::with_rules(facts.clone(), &[&profile.php.timezone]);
        if !ncm_core::tz::same(&profile.php.timezone, &facts.timezone, &zf) {
            v.ok = false;
            v.issues.push(ncm_api::ValidationIssue {
                field: "php.timezone".into(),
                severity: ncm_api::Severity::Critical,
                message: "valid-timezone-not-dsm".into(),
                args: [("zone".to_string(), profile.php.timezone.clone()), ("dsm".to_string(), facts.timezone.clone())]
                    .into_iter()
                    .collect(),
            });
        }
    }
    for (field, zone) in [("php.timezone", &profile.php.timezone), ("nextcloud.log_timezone", &profile.nextcloud.log_timezone)] {
        if !zone.is_empty() && zone != "UTC" && !crate::zones::exists(zone) {
            v.ok = false;
            v.issues.push(ncm_api::ValidationIssue {
                field: field.into(),
                severity: ncm_api::Severity::Critical,
                message: "valid-timezone-unknown".into(),
                args: [("zone".to_string(), zone.clone())].into_iter().collect(),
            });
        }
    }
    v
}

/// Targets, current values and recommendations of the settings page.
async fn instance_settings(State(app): State<Arc<App>>, Path(id): Path<String>) -> R<ncm_api::SettingsReport> {
    known(&app, &id)?;
    let app2 = Arc::clone(&app);
    tokio::task::spawn_blocking(move || crate::engine::settings_report(&app2, &id))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?
        .map(Json)
        .map_err(Failure::from)
}

// -------------------------------------------------------------- instances

async fn instances(State(app): State<Arc<App>>) -> R<Vec<ncm_api::InstanceSummary>> {
    Ok(Json(app.store.read(|s| s.instances.values().map(|r| s.summary_of(r)).collect())))
}

async fn discover(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    body: Option<Json<ncm_api::DiscoverRequest>>,
) -> R<ncm_api::Job> {
    let roots: Vec<String> =
        body.and_then(|Json(b)| b.path).map(|p| p.trim().trim_end_matches('/').to_string()).filter(|p| !p.is_empty()).into_iter().collect();
    if roots.iter().any(|r| !ncm_core::validate::valid_volume_path(r)) {
        return Err(fail(StatusCode::BAD_REQUEST, "path-invalid"));
    }
    // Reloading the page while a search runs joins that search.
    let running = app
        .jobs
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .values()
        .find(|j| j.kind == "discover" && matches!(j.state, ncm_api::JobState::Queued | ncm_api::JobState::Running))
        .cloned();
    if let Some(job) = running {
        return Ok(Json(job));
    }
    start(&app, &caller, Spec::Discover { roots: roots.clone() }, "discover", &roots.join(":"))
}

fn known(app: &App, id: &str) -> Result<crate::state::InstanceRecord, Failure> {
    app.store.read(|s| s.instances.get(id).cloned()).ok_or_else(|| fail(StatusCode::NOT_FOUND, "not-found"))
}

async fn instance(State(app): State<Arc<App>>, Path(id): Path<String>) -> R<InstanceDetail> {
    let r = known(&app, &id)?;
    Ok(Json(InstanceDetail {
        summary: app.store.read(|s| s.summary_of(&r)),
        observed: r.observed.clone(),
        profile: r.profile.clone(),
        findings: r.findings.clone(),
        project_managed: r.surroundings.project_managed,
    }))
}

#[derive(Deserialize)]
struct CheckQuery {
    #[serde(default)]
    deep: bool,
}

async fn check(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Query(q): Query<CheckQuery>,
) -> R<ncm_api::Job> {
    known(&app, &id)?;
    start(&app, &caller, Spec::Check { instance: id.clone(), deep: q.deep }, "check", &id)
}

#[derive(Deserialize)]
struct AdoptQuery {
    template: Option<ncm_api::TemplateId>,
}

async fn adopt(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Query(q): Query<AdoptQuery>,
) -> R<Profile> {
    let profile = crate::engine::adopt(&app, &id, q.template)?;
    record(&app, &caller, "adopt", &id, "ok");
    Ok(Json(profile))
}

/// Keeps the current value of a setting instead of the recommendation.
async fn keep(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<ncm_api::KeepRequest>,
) -> R<Value> {
    known(&app, &id)?;
    let (app2, id2, key) = (Arc::clone(&app), id.clone(), req.key.clone());
    tokio::task::spawn_blocking(move || crate::engine::keep_setting(&app2, &id2, &key))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?
        .map_err(Failure::from)?;
    record(&app, &caller, "keep", &id, &req.key);
    Ok(Json(json!({ "kept": req.key })))
}

async fn logs_seen(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<ncm_api::LogSeenRequest>,
) -> R<Value> {
    known(&app, &id)?;
    crate::engine::mark_logs(&app, &id, &req);
    record(&app, &caller, "logs-seen", &id, if req.seen { "done" } else { "shown again" });
    Ok(Json(json!({ "seen": req.seen })))
}

/// Asks the helper off the async threads.
async fn ask_helper(app: &Arc<App>, request: ncm_core::protocol::Request) -> Result<Value, Failure> {
    let app = Arc::clone(app);
    tokio::task::spawn_blocking(move || app.ask(&request))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?
        .map_err(|e| Failure::from(crate::engine::helper_error(&e)))
}

async fn log_files(State(app): State<Arc<App>>, Path(id): Path<String>) -> R<ncm_api::LogFiles> {
    let instance = known(&app, &id)?.reference();
    let v = ask_helper(&app, ncm_core::protocol::Request::LogFiles { instance }).await?;
    serde_json::from_value(v).map(Json).map_err(|_| fail(StatusCode::BAD_GATEWAY, "helper-protocol"))
}

async fn log_read(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<ncm_api::LogReadRequest>,
) -> R<ncm_api::LogPage> {
    let instance = known(&app, &id)?.reference();
    if !ncm_core::logview::valid_file(&req.file) || req.level > 4 || req.search.len() > 200 {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    if req.names {
        require_step_up(&app, &caller)?;
        if req.before.is_none() {
            record(&app, &caller, "log-names", &format!("{id} {}", req.file), "ok");
        }
    }
    let ncm_api::LogReadRequest { file, before, level, search, names } = req;
    let v = ask_helper(&app, ncm_core::protocol::Request::LogRead { instance, file, before, level, search, names }).await?;
    serde_json::from_value(v).map(Json).map_err(|_| fail(StatusCode::BAD_GATEWAY, "helper-protocol"))
}

async fn log_clear(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<ncm_api::LogClearRequest>,
) -> R<ncm_api::Job> {
    known(&app, &id)?;
    require_step_up(&app, &caller)?;
    start(&app, &caller, Spec::LogClear { instance: id.clone(), backup: req.backup }, "log-clear", &id)
}

async fn log_delete(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path((id, name)): Path<(String, String)>,
) -> R<Value> {
    let instance = known(&app, &id)?.reference();
    require_step_up(&app, &caller)?;
    if !ncm_core::logview::valid_copy(&name) {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let answer = ask_helper(&app, ncm_core::protocol::Request::LogDelete { instance, name: name.clone() }).await;
    record(&app, &caller, "log-delete", &format!("{id} {name}"), if answer.is_ok() { "ok" } else { "failed" });
    answer.map(Json)
}

async fn get_profile(State(app): State<Arc<App>>, Path(id): Path<String>) -> R<Option<Profile>> {
    Ok(Json(known(&app, &id)?.profile))
}

async fn put_profile(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(profile): Json<Profile>,
) -> R<Validation> {
    let r = known(&app, &id)?;
    if !r.adopted {
        return Err(fail(StatusCode::BAD_REQUEST, "not-adopted"));
    }
    let (facts, stored) = app.store.read(|s| (s.system.clone(), s.instances.get(&id).and_then(|r| r.profile.clone())));
    let v = target_validation(&profile, stored.as_ref(), &facts);
    if v.ok {
        let mut p = profile;
        p.template = ncm_api::TemplateId::Custom;
        app.store.write(|s| {
            if let Some(r) = s.instances.get_mut(&id) {
                if r.profile.as_ref() != Some(&p) {
                    r.target_before_save = r.profile.replace(p);
                }
                crate::engine::remember_recommendations(r, &facts);
            }
        });
        record(&app, &caller, "profile", &id, "saved");
    }
    Ok(Json(v))
}

async fn plan(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<PlanRequest>,
) -> R<ncm_api::Plan> {
    let app2 = Arc::clone(&app);
    let user = caller.user.clone();
    let plan = tokio::task::spawn_blocking(move || crate::engine::plan(&app2, &id, &req, &user))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))??;
    Ok(Json(plan))
}

async fn apply(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<ApplyRequest>,
) -> R<ncm_api::Job> {
    let stored = crate::engine::stored_plan(&app, &req.plan).ok_or_else(|| fail(StatusCode::NOT_FOUND, "plan-missing"))?;
    if stored.plan.instance != id {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    // Always, whatever the stored plan says: every change reaches root.
    require_step_up(&app, &caller)?;
    not_moved(&app, &id)?;
    start(&app, &caller, Spec::Apply { instance: id.clone(), plan: req.plan.clone() }, "apply", &format!("{id} {}", req.plan))
}

async fn update_info(State(app): State<Arc<App>>, Path(id): Path<String>) -> R<ncm_api::UpdateInfo> {
    let record = known(&app, &id)?;
    let info = tokio::task::spawn_blocking(move || crate::engine::update_info(&app, &record))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    Ok(Json(info))
}

async fn update(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<UpdateRequest>,
) -> R<ncm_api::Job> {
    let r = known(&app, &id)?;
    if !r.adopted {
        return Err(fail(StatusCode::BAD_REQUEST, "not-adopted"));
    }
    require_step_up(&app, &caller)?;
    not_moved(&app, &id)?;
    start(&app, &caller, Spec::Update { instance: id.clone(), request: req }, "update", &id)
}

async fn backups(State(app): State<Arc<App>>, Path(id): Path<String>) -> R<Vec<ncm_api::Backup>> {
    known(&app, &id)?;
    let jobs: Vec<ncm_api::Job> = app
        .jobs
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .values()
        .filter(|j| j.kind == "apply" && j.instance.as_deref() == Some(id.as_str()))
        .cloned()
        .collect();
    let mut list = Vec::new();
    for job in jobs {
        let Some(Spec::Apply { plan, .. }) = jobs::load_spec(&app.paths, &job.id) else { continue };
        let Some(stored) = crate::engine::stored_plan(&app, &plan) else { continue };
        list.push(ncm_api::Backup {
            id: plan.clone(),
            instance: id.clone(),
            created_at: job.created_at,
            reason: format!("apply:{}", job.id),
            items: stored.plan.changes.iter().map(|c| c.target.clone()).collect(),
            restorable: job.steps.iter().any(|s| s.state != ncm_api::StepState::Pending),
        });
    }
    list.sort_by_key(|x| std::cmp::Reverse(x.created_at));
    Ok(Json(list))
}

#[derive(Deserialize)]
struct RestoreRequest {
    backup: String,
}

async fn restore(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<RestoreRequest>,
) -> R<ncm_api::Job> {
    known(&app, &id)?;
    require_step_up(&app, &caller)?;
    not_moved(&app, &id)?;
    if !req.backup.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || req.backup.len() > 64 {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    start(&app, &caller, Spec::Restore { instance: id.clone(), backup: req.backup.clone() }, "restore", &format!("{id} {}", req.backup))
}

// ----------------------------------------------------------------- move

async fn move_packages(State(app): State<Arc<App>>, Path(id): Path<String>) -> R<Vec<ncm_api::MovePackage>> {
    known(&app, &id)?;
    let list = tokio::task::spawn_blocking(move || crate::engine::move_packages(&app, &id))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    Ok(Json(list))
}

async fn move_export(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<ncm_api::MoveExportRequest>,
) -> R<ncm_api::Job> {
    let r = known(&app, &id)?;
    // The helper refuses container projects the manager did not write.
    if r.kind == ncm_api::InstanceKind::Aio {
        return Err(fail(StatusCode::BAD_REQUEST, "move-native-only"));
    }
    require_step_up(&app, &caller)?;
    let target = req.target_dir.trim_end_matches('/').to_string();
    if !ncm_core::validate::valid_managed_path(&target) || target.split('/').count() < 3 || ncm_core::validate::is_inside(&target, &r.path)
    {
        return Err(fail(StatusCode::BAD_REQUEST, "move-target-invalid"));
    }
    if !ncm_core::movepkg::valid_passphrase(&req.passphrase) {
        return Err(fail(StatusCode::BAD_REQUEST, "move-passphrase-invalid"));
    }
    if req.final_state && r.moved_at.is_some() {
        return Err(fail(StatusCode::CONFLICT, "move-instance-moved"));
    }
    let action = if req.final_state { "move-export-final" } else { "move-export" };
    let spec =
        Spec::MoveExport { instance: id.clone(), target_dir: target.clone(), passphrase: req.passphrase, final_state: req.final_state };
    start(&app, &caller, spec, action, &format!("{id} {target}"))
}

/// The regular configuration backup of an installation and how it went.
async fn backup_plan(State(app): State<Arc<App>>, Path(id): Path<String>) -> R<ncm_api::BackupPlanState> {
    known(&app, &id)?;
    Ok(Json(app.store.read(|s| s.backup_plans.get(&id).cloned()).unwrap_or_default()))
}

/// Sets the plan. Needs step-up: whoever sets the key can open every later
/// backup.
async fn backup_plan_put(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(mut plan): Json<ncm_api::BackupPlan>,
) -> R<ncm_api::BackupPlanState> {
    let r = known(&app, &id)?;
    if r.kind == ncm_api::InstanceKind::Aio {
        return Err(fail(StatusCode::BAD_REQUEST, "move-native-only"));
    }
    require_step_up(&app, &caller)?;
    plan.target_dir = plan.target_dir.trim_end_matches('/').to_string();
    if let Some(problem) = ncm_core::movepkg::backup_plan_problem(&plan) {
        return Err(fail(StatusCode::BAD_REQUEST, problem));
    }
    if ncm_core::validate::is_inside(&plan.target_dir, &r.path) {
        return Err(fail(StatusCode::BAD_REQUEST, "move-target-invalid"));
    }
    if crate::helper::movepkg::parse_recipient(&plan.recipient).is_none() {
        return Err(fail(StatusCode::BAD_REQUEST, "backup-key-invalid"));
    }
    // The end of the key tells keys apart; all of it would flood the log.
    let detail = format!("{id} {} …{}", plan.target_dir, &plan.recipient[plan.recipient.len().saturating_sub(12)..]);
    let state = app.store.write(|s| {
        let b = s.backup_plans.entry(id.clone()).or_default();
        b.plan = Some(plan);
        b.last_error = None;
        b.clone()
    });
    record(&app, &caller, "backup-plan", &detail, "ok");
    Ok(Json(state))
}

/// Ends the regular backup; backups made so far stay.
async fn backup_plan_delete(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> R<Value> {
    known(&app, &id)?;
    require_step_up(&app, &caller)?;
    app.store.write(|s| s.backup_plans.remove(&id));
    record(&app, &caller, "backup-plan-delete", &id, "ok");
    Ok(Json(json!({ "removed": true })))
}

/// Makes a backup by the plan now.
async fn backup_plan_run(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> R<ncm_api::Job> {
    known(&app, &id)?;
    require_step_up(&app, &caller)?;
    not_moved(&app, &id)?;
    if app.store.read(|s| s.backup_plans.get(&id).is_none_or(|b| b.plan.is_none())) {
        return Err(fail(StatusCode::NOT_FOUND, "backup-plan-missing"));
    }
    if busy(&app) {
        return Err(fail(StatusCode::CONFLICT, "busy"));
    }
    start(&app, &caller, Spec::ConfigBackup { instance: id.clone() }, "config-backup", &id)
}

/// A new key pair for regular backups: shown once, never stored.
async fn move_key() -> R<ncm_api::MoveKey> {
    let (secret_key, recipient) = crate::helper::movepkg::new_key();
    Ok(Json(ncm_api::MoveKey { secret_key, recipient }))
}

/// Changes refused while the installation counts as moved.
fn not_moved(app: &App, id: &str) -> Result<(), Failure> {
    if app.store.read(|s| s.instances.get(id).is_some_and(|r| r.moved_at.is_some())) {
        return Err(fail(StatusCode::CONFLICT, "move-instance-moved"));
    }
    Ok(())
}

async fn unfinished(app: &Arc<App>) -> Result<Vec<ncm_api::MoveUnfinished>, Failure> {
    let app = Arc::clone(app);
    tokio::task::spawn_blocking(move || crate::engine::unfinished_imports(&app))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))
}

/// Trial imports that stopped before they were finished.
async fn move_unfinished(State(app): State<Arc<App>>) -> R<Vec<ncm_api::MoveUnfinished>> {
    Ok(Json(unfinished(&app).await?))
}

/// Discards one of them (job). Needs step-up.
async fn move_unfinished_discard(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Json(req): Json<ncm_api::MoveDiscardRequest>,
) -> R<ncm_api::Job> {
    require_step_up(&app, &caller)?;
    let import =
        unfinished(&app).await?.into_iter().find(|i| i.path == req.path).ok_or_else(|| fail(StatusCode::CONFLICT, "move-not-trial"))?;
    if busy(&app) {
        return Err(fail(StatusCode::CONFLICT, "busy"));
    }
    start(&app, &caller, Spec::MoveDiscardUnfinished { import }, "move-discard", &req.path)
}

/// Discards a trial import (job). Needs step-up.
async fn move_discard(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> R<ncm_api::Job> {
    let r = known(&app, &id)?;
    require_step_up(&app, &caller)?;
    if !app.store.read(|s| s.move_trials.contains(&r.path)) {
        return Err(fail(StatusCode::CONFLICT, "move-not-trial"));
    }
    if busy(&app) {
        return Err(fail(StatusCode::CONFLICT, "busy"));
    }
    start(&app, &caller, Spec::MoveDiscard { instance: id.clone() }, "move-discard", &format!("{id} {}", r.path))
}

/// The way back on the old NAS after a final state: maintenance mode off,
/// the background job tasks on again; the installation is not moved any
/// more. Needs step-up.
async fn move_back(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> R<Value> {
    let r = known(&app, &id)?;
    require_step_up(&app, &caller)?;
    if r.moved_at.is_none() {
        return Err(fail(StatusCode::CONFLICT, "move-instance-not-moved"));
    }
    let app2 = Arc::clone(&app);
    let reference = r.reference();
    let answer = tokio::task::spawn_blocking(move || app2.ask(&ncm_core::protocol::Request::MoveBack { instance: reference }))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    match answer {
        Ok(v) => {
            app.store.write(|s| {
                if let Some(x) = s.instances.get_mut(&id) {
                    x.moved_at = None;
                }
            });
            record(&app, &caller, "move-back", &id, "ok");
            Ok(Json(v))
        }
        Err(e) => {
            record(&app, &caller, "move-back", &id, "failed");
            Err(Failure::from(crate::engine::helper_error(&e)))
        }
    }
}

async fn move_package_delete(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path((id, name)): Path<(String, String)>,
) -> R<Value> {
    known(&app, &id)?;
    require_step_up(&app, &caller)?;
    let stored = app
        .store
        .read(|s| s.move_packages.iter().find(|p| p.instance == id && p.name == name).cloned())
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, "not-found"))?;
    let app2 = Arc::clone(&app);
    let dir = stored.dir.clone();
    let answer = tokio::task::spawn_blocking(move || app2.ask(&ncm_core::protocol::Request::MovePackageDelete { dir }))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    // A package removed by hand leaves the list too.
    match answer {
        Err(e) if e.code() != "move-package-missing" => {
            record(&app, &caller, "move-delete", &stored.dir, "failed");
            Err(Failure::from(crate::engine::helper_error(&e)))
        }
        _ => {
            app.store.write(|s| s.move_packages.retain(|p| !(p.instance == id && p.name == name)));
            record(&app, &caller, "move-delete", &stored.dir, "ok");
            Ok(Json(json!({ "removed": true })))
        }
    }
}

#[derive(Deserialize)]
struct ChunkQuery {
    #[serde(default)]
    offset: u64,
}

/// A piece of a file of a move package (encrypted parts and the manifest
/// only), for copying a package to another NAS.
async fn move_package_file(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path((id, name, file)): Path<(String, String, String)>,
    Query(q): Query<ChunkQuery>,
) -> R<ncm_api::MoveChunk> {
    known(&app, &id)?;
    if !ncm_core::movepkg::package_file(&file) {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let stored = app
        .store
        .read(|s| s.move_packages.iter().find(|p| p.instance == id && p.name == name).cloned())
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, "not-found"))?;
    if q.offset == 0 {
        record(&app, &caller, "move-download", &format!("{}/{file}", stored.dir), "ok");
    }
    let app2 = Arc::clone(&app);
    let request =
        ncm_core::protocol::Request::MovePackageRead { dir: stored.dir, file, offset: q.offset, length: ncm_core::movepkg::MAX_CHUNK };
    let v = tokio::task::spawn_blocking(move || app2.ask(&request))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?
        .map_err(|e| Failure::from(crate::engine::helper_error(&e)))?;
    serde_json::from_value(v).map(Json).map_err(|_| fail(StatusCode::BAD_GATEWAY, "helper-protocol"))
}

/// Checks a move package on this NAS (job); nothing changes.
async fn move_inspect(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Json(req): Json<ncm_api::MoveInspectRequest>,
) -> R<ncm_api::Job> {
    let dir = req.dir.trim_end_matches('/').to_string();
    if !ncm_core::movepkg::valid_package_dir(&dir) {
        return Err(fail(StatusCode::BAD_REQUEST, "move-package-invalid"));
    }
    if !ncm_core::movepkg::valid_passphrase(&req.passphrase) {
        return Err(fail(StatusCode::BAD_REQUEST, "move-passphrase-invalid"));
    }
    if !ncm_core::movepkg::valid_path_map(&req.path_map) {
        return Err(fail(StatusCode::BAD_REQUEST, "move-path-map-invalid"));
    }
    start(&app, &caller, Spec::MoveInspect { dir: dir.clone(), passphrase: req.passphrase, path_map: req.path_map }, "move-inspect", &dir)
}

// ------------------------------------------------------- move sources

fn remote_failure(e: ApiError) -> Failure {
    let status = match e.code.as_str() {
        "not-found" => StatusCode::NOT_FOUND,
        "invalid" => StatusCode::BAD_REQUEST,
        c if c.starts_with("move-source-step-up") => StatusCode::FORBIDDEN,
        _ => StatusCode::BAD_GATEWAY,
    };
    Failure(status, e)
}

/// A request to a paired old NAS on a worker thread.
async fn remote_call(app: &Arc<App>, id: &str, method: &'static str, path: String, body: Option<Value>) -> Result<Value, Failure> {
    if !ncm_core::pairing::valid_remote_id(id) {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let app = Arc::clone(app);
    let id = id.to_string();
    tokio::task::spawn_blocking(move || crate::remote::Remote::open(&app, &id)?.json(method, &path, body.as_ref(), 120))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?
        .map_err(remote_failure)
}

async fn move_sources(State(app): State<Arc<App>>) -> R<Vec<ncm_api::MoveSource>> {
    Ok(Json(app.store.read(|s| s.move_sources.iter().map(crate::remote::StoredSource::summary).collect())))
}

/// Pairs this NAS with an old NAS (its pairing code); needs step-up.
async fn move_source_add(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Json(req): Json<ncm_api::MoveSourceRequest>,
) -> R<ncm_api::MoveSource> {
    require_step_up(&app, &caller)?;
    if req.pairing.len() > 4096 {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let name: String = format!("Move to {}", std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim())
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_.()".contains(*c))
        .take(64)
        .collect();
    let app2 = Arc::clone(&app);
    let source = tokio::task::spawn_blocking(move || crate::remote::pair(&app2, &req.pairing, &name))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?
        .map_err(|e| {
            let status = if e.code == "move-source-code" { StatusCode::BAD_REQUEST } else { StatusCode::BAD_GATEWAY };
            Failure(status, e)
        })?;
    app.store.write(|s| s.move_sources.push(source.clone()));
    record(&app, &caller, "move-source-add", &source.host, "ok");
    Ok(Json(source.summary()))
}

async fn move_source_remove(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> R<Value> {
    require_step_up(&app, &caller)?;
    let host = app
        .store
        .read(|s| s.move_sources.iter().find(|x| x.id == id).map(|x| x.host.clone()))
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, "not-found"))?;
    let app2 = Arc::clone(&app);
    let id2 = id.clone();
    let revoked = tokio::task::spawn_blocking(move || crate::remote::remove(&app2, &id2))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?
        .map_err(remote_failure)?;
    record(&app, &caller, "move-source-remove", &host, if revoked { "ok" } else { "not revoked on the old NAS" });
    Ok(Json(json!({ "removed": true, "revoked": revoked })))
}

async fn move_source_instances(State(app): State<Arc<App>>, Path(id): Path<String>) -> R<Value> {
    remote_call(&app, &id, "GET", "/api/v1/instances".into(), None).await.map(Json)
}

async fn move_source_packages(State(app): State<Arc<App>>, Path((id, inst)): Path<(String, String)>) -> R<Value> {
    if !ncm_core::pairing::valid_remote_id(&inst) {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    remote_call(&app, &id, "GET", format!("/api/v1/instances/{inst}/move-packages"), None).await.map(Json)
}

/// The old NAS's password check: passed through, never stored.
async fn move_source_step_up(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<StepUpRequest>,
) -> R<Value> {
    if req.password.is_empty() || req.password.len() > 512 {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let body = serde_json::to_value(&req).map_err(|_| fail(StatusCode::BAD_REQUEST, "invalid"))?;
    let answer = remote_call(&app, &id, "POST", "/api/v1/auth/step-up".into(), Some(body)).await;
    record(&app, &caller, "move-source-step-up", &id, if answer.is_ok() { "ok" } else { "failed" });
    answer.map(Json)
}

/// Makes a package on the old NAS (its job); the old NAS asks for its own
/// password confirmation.
async fn move_source_export(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path((id, inst)): Path<(String, String)>,
    Json(req): Json<ncm_api::MoveExportRequest>,
) -> R<Value> {
    if !ncm_core::pairing::valid_remote_id(&inst) || !ncm_core::movepkg::valid_passphrase(&req.passphrase) {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let body = serde_json::to_value(&req).map_err(|_| fail(StatusCode::BAD_REQUEST, "invalid"))?;
    let answer = remote_call(&app, &id, "POST", format!("/api/v1/instances/{inst}/move-packages"), Some(body)).await;
    record(&app, &caller, "move-source-export", &format!("{id} {inst}"), if answer.is_ok() { "ok" } else { "failed" });
    answer.map(Json)
}

async fn move_source_job(State(app): State<Arc<App>>, Path((id, job)): Path<(String, String)>) -> R<Value> {
    if !ncm_core::pairing::valid_remote_id(&job) {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    remote_call(&app, &id, "GET", format!("/api/v1/jobs/{job}"), None).await.map(Json)
}

/// Copies a package from the old NAS to a folder here (job); needs step-up.
async fn move_source_fetch(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(req): Json<ncm_api::MoveFetchRequest>,
) -> R<ncm_api::Job> {
    require_step_up(&app, &caller)?;
    if !app.store.read(|s| s.move_sources.iter().any(|x| x.id == id)) {
        return Err(fail(StatusCode::NOT_FOUND, "not-found"));
    }
    let target = req.target_dir.trim_end_matches('/').to_string();
    let ok = ncm_core::pairing::valid_remote_id(&req.instance)
        && ncm_core::movepkg::valid_dir_name(&req.name)
        && ncm_core::movepkg::valid_package_dir(&format!("{target}/{}", req.name));
    if !ok {
        return Err(fail(StatusCode::BAD_REQUEST, "move-target-invalid"));
    }
    let spec = Spec::MoveFetch { source: id.clone(), instance: req.instance, name: req.name.clone(), target_dir: target.clone() };
    start(&app, &caller, spec, "move-fetch", &format!("{target}/{}", req.name))
}

async fn move_received(State(app): State<Arc<App>>) -> R<Vec<ncm_api::MovePackage>> {
    let list = tokio::task::spawn_blocking(move || crate::engine::received_packages(&app))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    Ok(Json(list))
}

/// Sets an installation up from a move package (job); needs step-up.
async fn move_import(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Json(req): Json<ncm_api::MoveImportRequest>,
) -> R<ncm_api::Job> {
    require_step_up(&app, &caller)?;
    let dir = req.dir.trim_end_matches('/').to_string();
    if !ncm_core::movepkg::valid_package_dir(&dir) {
        return Err(fail(StatusCode::BAD_REQUEST, "move-package-invalid"));
    }
    if !ncm_core::movepkg::valid_passphrase(&req.passphrase) {
        return Err(fail(StatusCode::BAD_REQUEST, "move-passphrase-invalid"));
    }
    if busy(&app) {
        return Err(fail(StatusCode::CONFLICT, "busy"));
    }
    if !ncm_core::movepkg::valid_path_map(&req.path_map) {
        return Err(fail(StatusCode::BAD_REQUEST, "move-path-map-invalid"));
    }
    if !ncm_core::movepkg::valid_database_password(&req.database_root_password) {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let spec = Spec::MoveImport {
        dir: dir.clone(),
        passphrase: req.passphrase,
        path_map: req.path_map,
        database_root_password: req.database_root_password,
    };
    start(&app, &caller, spec, "move-import", &dir)
}

/// A random passphrase for a move package: shown once, never stored.
async fn move_passphrase() -> R<ncm_api::MovePassphrase> {
    use rand_core::RngCore;
    let mut bytes = [0u8; 30];
    rand_core::OsRng.fill_bytes(&mut bytes);
    Ok(Json(ncm_api::MovePassphrase { passphrase: ncm_core::movepkg::passphrase_from(&bytes) }))
}

async fn install(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Json(req): Json<InstallRequest>) -> R<ncm_api::Job> {
    require_step_up(&app, &caller)?;
    let user_ok = !req.admin_user.is_empty()
        && req.admin_user.len() <= 64
        && req.admin_user.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if !user_ok || req.admin_password.len() < 10 {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let facts = app.store.read(|s| s.system.clone());
    if !ncm_core::validate::validate(&req.profile, &facts).ok {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid-profile"));
    }
    let target = req.profile.hostname.clone();
    start(&app, &caller, Spec::Install { request: Box::new(req) }, "install", &target)
}

// ------------------------------------------------------------------- jobs

async fn job_list(State(app): State<Arc<App>>) -> R<Vec<ncm_api::Job>> {
    let mut list: Vec<ncm_api::Job> = app.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).values().cloned().collect();
    list.sort_by_key(|x| std::cmp::Reverse(x.created_at));
    list.truncate(100);
    Ok(Json(list))
}

async fn job(State(app): State<Arc<App>>, Path(id): Path<String>) -> R<ncm_api::Job> {
    app.jobs
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&id)
        .cloned()
        .map(Json)
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, "job-missing"))
}

async fn job_resume(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> R<ncm_api::Job> {
    let job = app
        .jobs
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&id)
        .cloned()
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, "job-missing"))?;
    if !matches!(job.state, ncm_api::JobState::Paused | ncm_api::JobState::Failed) {
        return Err(fail(StatusCode::CONFLICT, "busy"));
    }
    let spec = jobs::load_spec(&app.paths, &id).ok_or_else(|| fail(StatusCode::NOT_FOUND, "job-missing"))?;
    // Every job that changes the NAS needs the password again to go on.
    let changes = matches!(
        spec,
        Spec::Apply { .. }
            | Spec::Update { .. }
            | Spec::Install { .. }
            | Spec::Restore { .. }
            | Spec::MoveExport { .. }
            | Spec::ConfigBackup { .. }
            | Spec::MoveDiscard { .. }
            | Spec::LogClear { .. }
            | Spec::MoveDiscardUnfinished { .. }
            | Spec::MoveFetch { .. }
            | Spec::MoveImport { .. }
    );
    if changes {
        require_step_up(&app, &caller)?;
        if busy(&app) {
            return Err(fail(StatusCode::CONFLICT, "busy"));
        }
    }
    jobs::launch(&app, &id, spec);
    record(&app, &caller, "resume", &id, "started");
    Ok(Json(job))
}

async fn job_cancel(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> R<ncm_api::Job> {
    let mut jobs = app.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let job = jobs.get_mut(&id).ok_or_else(|| fail(StatusCode::NOT_FOUND, "job-missing"))?;
    if !job.state.finished() {
        job.state = ncm_api::JobState::Cancelled;
    }
    let out = job.clone();
    drop(jobs);
    record(&app, &caller, "cancel", &id, "ok");
    Ok(Json(out))
}

async fn audit_list(State(app): State<Arc<App>>) -> R<Vec<AuditEntry>> {
    Ok(Json(audit_tail(&app.paths, 500)))
}

// ---------------------------------------------------- devices and step-up

async fn devices(State(app): State<Arc<App>>) -> R<Vec<Device>> {
    Ok(Json(app.devices.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.iter().map(|d| d.device.clone()).collect()))
}

/// The id of the calling device; a DSM session has no place for messages.
fn device_id(caller: &Caller) -> Result<&str, Failure> {
    caller
        .key
        .strip_prefix("device:")
        .filter(|_| caller.mode == AuthMode::Device)
        .ok_or_else(|| fail(StatusCode::FORBIDDEN, "push-device-only"))
}

fn push_state(app: &App, device: &str) -> R<PushInfo> {
    let key = crate::push::public_key(app).map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    let active = {
        let store = app.devices.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        store.devices.iter().any(|d| d.device.id == device && d.push.is_some())
    };
    Ok(Json(PushInfo { key, active, latest: app.store.read(|s| s.message_last) }))
}

async fn push_info(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<PushInfo> {
    push_state(&app, device_id(&caller)?)
}

async fn push_on(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Json(req): Json<PushRequest>) -> R<PushInfo> {
    let device = device_id(&caller)?;
    if !crate::push::valid_token(&req.token) {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let before = push_state(&app, device)?.active;
    crate::push::set_target(&app, device, None, Some(&req.token));
    // The app says it again at every start; only a change is worth a line.
    if !before {
        record(&app, &caller, "notifications", device, "on");
    }
    push_state(&app, device)
}

async fn push_off(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<PushInfo> {
    let device = device_id(&caller)?;
    crate::push::set_target(&app, device, None, None);
    record(&app, &caller, "notifications", device, "off");
    push_state(&app, device)
}

async fn push_test(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<PushInfo> {
    nudge_device(app, &caller, crate::push::test).await
}

async fn push_check(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<PushInfo> {
    nudge_device(app, &caller, crate::push::check).await
}

async fn nudge_device(app: Arc<App>, caller: &Caller, send: fn(&App, &str) -> Option<crate::push::Sent>) -> R<PushInfo> {
    let device = device_id(caller)?.to_string();
    let (app2, id) = (Arc::clone(&app), device.clone());
    let sent =
        tokio::task::spawn_blocking(move || send(&app2, &id)).await.map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    match sent {
        Some(crate::push::Sent::Ok) => push_state(&app, &device),
        Some(crate::push::Sent::Failed) => Err(fail(StatusCode::BAD_GATEWAY, "push-unreachable")),
        Some(crate::push::Sent::Gone) | None => Err(fail(StatusCode::CONFLICT, "push-gone")),
    }
}

#[derive(serde::Deserialize)]
struct MessagesQuery {
    #[serde(default)]
    after: u64,
}

async fn messages(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Query(q): Query<MessagesQuery>,
) -> R<Vec<ncm_api::Message>> {
    Ok(Json(crate::push::after(&app, q.after, device_id(&caller).ok())))
}

/// Address of this NAS in the local network. Nothing is sent: connecting a
/// UDP socket only makes the system choose the interface.
fn lan_address() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

/// How apps reach this NAS. `window` is the address DSM is open at now.
fn connection_info(app: &App, window: &str) -> ncm_api::ConnectionInfo {
    use ncm_core::pairing::{api_address, base_address, relay_host};
    let (mut facts, set) = app.store.read(|s| (s.system.clone(), s.settings.internet_address.clone()));
    if facts.dsm_https_port == 0 {
        // Not asked since the update to the version that knows addresses.
        facts = crate::engine::facts(app);
    }
    let internet = match set {
        Some(a) => Some(a).filter(|a| !a.is_empty()),
        None => Some(facts.external_address.clone()).filter(|a| !a.is_empty()),
    };
    let window = api_address(window).filter(|(h, _)| !relay_host(h) && h != "localhost" && !h.starts_with("127."));
    let port = if facts.dsm_https_port > 0 { facts.dsm_https_port } else { window.as_ref().map_or(5001, |(_, p)| *p) };
    let mut local: Vec<String> = Vec::new();
    for (host, port) in lan_address().map(|ip| (ip.to_string(), port)).into_iter().chain(window) {
        let host = if host.contains(':') { format!("[{host}]") } else { host };
        if let Some(a) = base_address(&format!("{host}:{port}"))
            && !local.contains(&a)
            && internet.as_ref() != Some(&a)
        {
            local.push(a);
        }
    }
    let mut pins: Vec<String> = Vec::new();
    for a in local.iter().chain(&internet) {
        let name = a.trim_start_matches("https://").rsplit_once(':').map_or(a.trim_start_matches("https://"), |(h, _)| h);
        if let Some(pin) = crate::localdsm::own_certificate_pin(name.trim_matches(['[', ']']), port)
            && !pins.contains(&pin)
        {
            pins.push(pin);
        }
    }
    ncm_api::ConnectionInfo { local, internet, pins }
}

async fn connection(State(app): State<Arc<App>>) -> R<ncm_api::ConnectionInfo> {
    let window = app.public_url.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    tokio::task::spawn_blocking(move || connection_info(&app, &window))
        .await
        .map(Json)
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))
}

async fn pairing(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<ncm_api::PairingOffer> {
    if caller.mode != AuthMode::DsmSession {
        return Err(fail(StatusCode::FORBIDDEN, "pairing-from-dsm-only"));
    }
    if !app.store.read(|s| s.settings.remote_access) {
        return Err(fail(StatusCode::FORBIDDEN, "auth-remote-off"));
    }
    require_step_up(&app, &caller)?;
    let url = app.public_url.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let host = url.trim_start_matches("https://").split('/').next().unwrap_or("127.0.0.1:5001").to_string();
    let (h, port) = host.rsplit_once(':').map_or((host.clone(), 443), |(h, p)| (h.to_string(), p.parse().unwrap_or(443)));
    let (app2, window) = (Arc::clone(&app), url.clone());
    let (pin, ways) = tokio::task::spawn_blocking(move || {
        (crate::localdsm::certificate_pin(&h, port).unwrap_or_default(), connection_info(&app2, &window))
    })
    .await
    .unwrap_or_default();
    let offer = app.pairings.offer(&caller.user, &url, &pin, ways, ncm_core::now());
    record(&app, &caller, "pairing-offer", "", "ok");
    Ok(Json(offer))
}

async fn pair(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<PairRequest>) -> R<PairAnswer> {
    let now = ncm_core::now();
    let from = header_str(&headers, gateway::REMOTE).unwrap_or("local").to_string();
    let key = format!("pair:{from}");
    if !app.store.read(|s| s.settings.remote_access) {
        return Err(fail(StatusCode::FORBIDDEN, "auth-remote-off"));
    }
    if app.attempts.blocked(&key, now) {
        return Err(fail(StatusCode::TOO_MANY_REQUESTS, "rate-limited"));
    }
    let name: String = req.name.chars().filter(|c| c.is_alphanumeric() || " -_.()".contains(*c)).take(64).collect();
    if !crate::auth::valid_public_key(&req.public_key) || name.trim().is_empty() {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let Some(user) = app.pairings.redeem(&req.code, now) else {
        app.attempts.fail(&key, now);
        return Err(fail(StatusCode::UNAUTHORIZED, "pairing-code"));
    };
    let mut lifetime = u64::from(app.store.read(|s| s.settings.device_lifetime_days)) * 86400;
    // Another NAS that fetches a move package needs days, not months.
    let for_move = req.purpose.as_deref() == Some("move");
    if for_move {
        lifetime = lifetime.min(MOVE_DEVICE_SECONDS);
    }
    let device = Device {
        id: crate::auth::random_token(12),
        name: name.trim().into(),
        user: user.clone(),
        created_at: now,
        last_used: None,
        expires_at: now + lifetime,
        notifications: false,
    };
    {
        let mut store = app.devices.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        store.devices.push(StoredDevice {
            device: device.clone(),
            public_key: req.public_key.clone(),
            expires_latest: for_move.then_some(device.expires_at),
            push: None,
        });
        let _ = store.save(&app.paths.devices());
    }
    let caller = Caller {
        user: user.clone(),
        mode: AuthMode::Device,
        key: String::new(),
        device_name: Some(device.name.clone()),
        from,
        language: "en".into(),
    };
    record(&app, &caller, "pair", &device.id, "ok");
    Ok(Json(PairAnswer { device_id: device.id, user, expires_at: device.expires_at }))
}

async fn revoke(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> R<Value> {
    // A device may always give up its own pairing (a move's new NAS at the end).
    let itself = caller.mode == AuthMode::Device && caller.key == format!("device:{id}");
    if !itself {
        require_step_up(&app, &caller)?;
    }
    let removed = {
        let mut store = app.devices.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let before = store.devices.len();
        store.devices.retain(|d| d.device.id != id);
        let _ = store.save(&app.paths.devices());
        before != store.devices.len()
    };
    record(&app, &caller, "revoke-device", &id, if removed { "ok" } else { "unknown" });
    Ok(Json(json!({ "removed": removed })))
}

async fn step_up(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Json(req): Json<StepUpRequest>) -> R<StepUpAnswer> {
    let now = ncm_core::now();
    if app.attempts.blocked(&caller.key, now) {
        return Err(fail(StatusCode::TOO_MANY_REQUESTS, "rate-limited"));
    }
    if req.password.is_empty() || req.password.len() > 512 {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let app2 = Arc::clone(&app);
    let user = caller.user.clone();
    let result = tokio::task::spawn_blocking(move || app2.passwords.check(&user, &req.password, req.otp.as_deref()))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    use crate::localdsm::Check;
    match result {
        Check::Ok => {
            app.attempts.clear(&caller.key);
            let until = app.step_ups.grant(&caller.key, now);
            record(&app, &caller, "step-up", "", "ok");
            Ok(Json(StepUpAnswer { until }))
        }
        Check::NeedsCode => Err(fail(StatusCode::UNAUTHORIZED, "step-up-code-needed")),
        other => {
            app.attempts.fail(&caller.key, now);
            record(&app, &caller, "step-up", "", "failed");
            let code = match other {
                Check::WrongCode => "step-up-code-wrong",
                Check::Blocked => "step-up-blocked",
                Check::Error(_) => "step-up-unavailable",
                _ => "step-up-wrong",
            };
            Err(fail(StatusCode::UNAUTHORIZED, code))
        }
    }
}

// ------------------------------------------------------- settings, helper

async fn settings(State(app): State<Arc<App>>) -> R<Settings> {
    Ok(Json(app.store.read(|s| s.settings.clone())))
}

async fn put_settings(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Json(new): Json<Settings>) -> R<Settings> {
    let old = app.store.read(|s| s.settings.clone());
    if new != old {
        require_step_up(&app, &caller)?;
    }
    if new.remote_access && !old.remote_access && caller.mode != AuthMode::DsmSession {
        return Err(fail(StatusCode::FORBIDDEN, "pairing-from-dsm-only"));
    }
    if new.drift_check_hours > 24 * 7 || !(1..=365).contains(&new.device_lifetime_days) {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let mut new = new;
    if let Some(a) = new.internet_address.as_mut().filter(|a| !a.trim().is_empty()) {
        *a = ncm_core::pairing::base_address(a).ok_or_else(|| fail(StatusCode::BAD_REQUEST, "internet-address"))?;
    }
    app.store.write(|s| s.settings = new.clone());
    record(&app, &caller, "settings", "", &format!("remote_access={}", new.remote_access));
    Ok(Json(new))
}

async fn helper_status_route(State(app): State<Arc<App>>) -> R<HelperStatus> {
    let status = tokio::task::spawn_blocking(move || helper_status(&app)).await.unwrap_or(HelperStatus {
        state: HelperState::Missing,
        version: None,
        last_seen: None,
        by_package: crate::state::COMMUNITY,
    });
    Ok(Json(status))
}

async fn helper_task(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<HelperTask> {
    // The wizard of Package Center does this for SynoCommunity's package.
    if crate::state::COMMUNITY {
        return Err(fail(StatusCode::NOT_FOUND, "not-found"));
    }
    let path = std::env::current_exe().map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    let package_bin = std::path::PathBuf::from(format!("/var/packages/{}/target/bin/ncmanager", crate::state::PACKAGE));
    let bin = if package_bin.exists() { package_bin } else { path };
    let hash = crate::helper::hash_file(&bin).ok_or_else(|| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    let signed = crate::task_script::release_signed(&bin);
    app.store.write(|s| s.helper_trusted = Some(hash.clone()));
    record(&app, &caller, "helper-task", "", if signed { "script issued (signed)" } else { "script issued (unsigned)" });
    Ok(Json(HelperTask {
        task_name: crate::helper::tasks::HELPER_TASK.into(),
        script: crate::task_script::script(&hash),
        trusted_sha256: hash,
        signed,
    }))
}

/// Asks a running helper task to end, so DSM can start the newly saved script.
async fn helper_restart(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<Value> {
    let marker = app.paths.var.join("run/helper-restart");
    std::fs::write(&marker, ncm_core::now().to_string()).map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    record(&app, &caller, "helper-restart", "", "requested");
    Ok(Json(json!({ "requested": true })))
}

// ------------------------------------------------------------------ redis

/// The Redis servers of the NAS, and which ones Nextcloud may use.
async fn redis_sources(State(app): State<Arc<App>>) -> R<ncm_api::RedisSources> {
    let v = tokio::task::spawn_blocking(move || {
        let uses = app.store.read(|s| s.instances.values().filter_map(|r| crate::engine::redis_use(r, r.observed.as_ref()?)).collect());
        app.ask(&ncm_core::protocol::Request::RedisSources { uses })
    })
    .await
    .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?
    .map_err(|e| Failure::from(crate::engine::helper_error(&e)))?;
    serde_json::from_value(v).map(Json).map_err(|_| fail(StatusCode::BAD_GATEWAY, "helper-protocol"))
}

/// Stores the password of an external Redis as a secret (never returned).
async fn redis_password(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Json(req): Json<ncm_api::RedisPassword>,
) -> R<Value> {
    require_step_up(&app, &caller)?;
    let name = ncm_core::config::secret::REDIS_EXTERNAL;
    if !ncm_core::protocol::valid_secret_value(name, &req.password) {
        return Err(fail(StatusCode::BAD_REQUEST, "redis-password-invalid"));
    }
    let app2 = Arc::clone(&app);
    tokio::task::spawn_blocking(move || app2.ask(&ncm_core::protocol::Request::SetSecret { name: name.into(), value: req.password }))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?
        .map_err(|e| Failure::from(crate::engine::helper_error(&e)))?;
    record(&app, &caller, "redis-password", "", "stored");
    Ok(Json(json!({ "stored": true })))
}

/// Adds SynoCommunity to Package Center's sources (nothing is installed).
async fn add_synocommunity(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<Value> {
    require_step_up(&app, &caller)?;
    let app2 = Arc::clone(&app);
    let v = tokio::task::spawn_blocking(move || app2.ask(&ncm_core::protocol::Request::AddSynoCommunity))
        .await
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?
        .map_err(|e| match e.code().as_str() {
            "package-source-failed" => fail(StatusCode::BAD_GATEWAY, "package-source-failed"),
            _ => Failure::from(crate::engine::helper_error(&e)),
        })?;
    record(&app, &caller, "package-source", "SynoCommunity", "ok");
    Ok(Json(v))
}

// ----------------------------------------------------- diagnostics, drift

async fn diagnostics(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<ncm_api::Job> {
    start(&app, &caller, Spec::Diagnostics, "diagnostics", "")
}

async fn reports(State(app): State<Arc<App>>) -> R<Vec<ncm_api::DiagnosticReport>> {
    let mut list = Vec::new();
    if let Ok(entries) = std::fs::read_dir(app.paths.reports()) {
        for e in entries.filter_map(Result::ok) {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(stamp) = name.strip_prefix("diagnostic-report-").and_then(|s| s.strip_suffix(".tar.gz")) else { continue };
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            list.push(ncm_api::DiagnosticReport {
                id: stamp.into(),
                created_at: stamp.parse().unwrap_or(0),
                size,
                verified: true,
                file_name: name,
            });
        }
    }
    list.sort_by_key(|x| std::cmp::Reverse(x.created_at));
    Ok(Json(list))
}

async fn report_file(
    State(app): State<Arc<App>>,
    Extension(caller): Extension<Caller>,
    Path(file): Path<String>,
) -> Result<Response, Failure> {
    let ok = file.starts_with("diagnostic-report-")
        && file.ends_with(".tar.gz")
        && file.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c));
    if !ok {
        return Err(fail(StatusCode::BAD_REQUEST, "invalid"));
    }
    let bytes = std::fs::read(app.paths.reports().join(&file)).map_err(|_| fail(StatusCode::NOT_FOUND, "not-found"))?;
    record(&app, &caller, "download-report", &file, "ok");
    Ok((
        [(header::CONTENT_TYPE, "application/gzip".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{file}\""))],
        Bytes::from(bytes),
    )
        .into_response())
}

async fn drift(State(app): State<Arc<App>>) -> R<Option<ncm_api::DriftReport>> {
    Ok(Json(app.store.read(|s| s.drift.clone())))
}

async fn drift_now(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> R<ncm_api::Job> {
    start(&app, &caller, Spec::Drift, "drift", "")
}

async fn openapi() -> Json<Value> {
    Json(crate::openapi::document())
}

/// Lines for the agent log, never with secrets.
#[allow(dead_code)]
fn log_fields(fields: &BTreeMap<String, String>) -> String {
    fields.iter().map(|(k, v)| format!("{k}={}", ncm_core::secrets::mask_line(v))).collect::<Vec<_>>().join(" ")
}
