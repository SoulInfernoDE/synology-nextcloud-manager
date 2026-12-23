//! The OpenAPI 3.1 description of the API, built from the API types.
//! `docs/openapi.json` is generated from it (`ncmanager openapi`) and a test
//! checks that the file is current.

use serde_json::{Map, Value, json};
use utoipa::openapi::RefOr;
use utoipa::openapi::schema::Schema;

fn collect<T: utoipa::ToSchema>(out: &mut Vec<(String, RefOr<Schema>)>) {
    out.push((T::name().into_owned(), T::schema()));
    T::schemas(out);
}

fn schemas() -> Map<String, Value> {
    use ncm_api::*;
    let mut list: Vec<(String, RefOr<Schema>)> = Vec::new();
    collect::<ApiError>(&mut list);
    collect::<Info>(&mut list);
    collect::<SessionInfo>(&mut list);
    collect::<AuthMode>(&mut list);
    collect::<HelperStatus>(&mut list);
    collect::<HelperState>(&mut list);
    collect::<HelperTask>(&mut list);
    collect::<SystemFacts>(&mut list);
    collect::<VolumeInfo>(&mut list);
    collect::<Settings>(&mut list);
    collect::<InstanceKind>(&mut list);
    collect::<InstanceSummary>(&mut list);
    collect::<Health>(&mut list);
    collect::<FindingCounts>(&mut list);
    collect::<Group>(&mut list);
    collect::<Severity>(&mut list);
    collect::<Finding>(&mut list);
    collect::<InstanceDetail>(&mut list);
    collect::<Observed>(&mut list);
    collect::<WebServiceInfo>(&mut list);
    collect::<PortalInfo>(&mut list);
    collect::<DatabaseInfo>(&mut list);
    collect::<DatabaseAdvice>(&mut list);
    collect::<DatabaseVerdict>(&mut list);
    collect::<ServiceKind>(&mut list);
    collect::<ServiceImage>(&mut list);
    collect::<ServiceUpdate>(&mut list);
    collect::<RedisInfo>(&mut list);
    collect::<CronTaskInfo>(&mut list);
    collect::<PermissionReport>(&mut list);
    collect::<SetupCheck>(&mut list);
    collect::<LogSummary>(&mut list);
    collect::<LogGroup>(&mut list);
    collect::<RuntimeStats>(&mut list);
    collect::<DockerInfo>(&mut list);
    collect::<Plan>(&mut list);
    collect::<Change>(&mut list);
    collect::<Backup>(&mut list);
    collect::<JobState>(&mut list);
    collect::<StepState>(&mut list);
    collect::<Job>(&mut list);
    collect::<JobStep>(&mut list);
    collect::<InstallRequest>(&mut list);
    collect::<UpdateRequest>(&mut list);
    collect::<UpdateInfo>(&mut list);
    collect::<PlanRequest>(&mut list);
    collect::<KeepRequest>(&mut list);
    collect::<LogSeenRequest>(&mut list);
    collect::<LogFiles>(&mut list);
    collect::<LogFile>(&mut list);
    collect::<LogReadRequest>(&mut list);
    collect::<LogPage>(&mut list);
    collect::<LogLine>(&mut list);
    collect::<LogDetail>(&mut list);
    collect::<LogClearRequest>(&mut list);
    collect::<DiscoverRequest>(&mut list);
    collect::<ApplyRequest>(&mut list);
    collect::<Validation>(&mut list);
    collect::<ValidationIssue>(&mut list);
    collect::<TemplateInfo>(&mut list);
    collect::<TemplateId>(&mut list);
    collect::<AuditEntry>(&mut list);
    collect::<Device>(&mut list);
    collect::<PairingOffer>(&mut list);
    collect::<PairingPayload>(&mut list);
    collect::<ConnectionInfo>(&mut list);
    collect::<PushInfo>(&mut list);
    collect::<PushRequest>(&mut list);
    collect::<Message>(&mut list);
    collect::<MessageKind>(&mut list);
    collect::<OwnServiceInfo>(&mut list);
    collect::<PairRequest>(&mut list);
    collect::<PairAnswer>(&mut list);
    collect::<StepUpRequest>(&mut list);
    collect::<StepUpAnswer>(&mut list);
    collect::<DiagnosticReport>(&mut list);
    collect::<DriftReport>(&mut list);
    collect::<Profile>(&mut list);
    collect::<SettingsArea>(&mut list);
    collect::<SettingState>(&mut list);
    collect::<Difference>(&mut list);
    collect::<CliIni>(&mut list);
    collect::<Guide>(&mut list);
    collect::<Snippet>(&mut list);
    collect::<SettingsReport>(&mut list);
    collect::<RedisSources>(&mut list);
    collect::<RedisCandidate>(&mut list);
    collect::<RedisCandidateKind>(&mut list);
    collect::<RedisPassword>(&mut list);
    collect::<MovePackage>(&mut list);
    collect::<MoveExportRequest>(&mut list);
    collect::<MovePassphrase>(&mut list);
    collect::<MoveKey>(&mut list);
    collect::<MoveUnfinished>(&mut list);
    collect::<MoveDiscardRequest>(&mut list);
    collect::<BackupPlan>(&mut list);
    collect::<BackupPlanState>(&mut list);
    collect::<MoveInspectRequest>(&mut list);
    collect::<MoveInspection>(&mut list);
    collect::<MoveCheck>(&mut list);
    collect::<MoveChunk>(&mut list);
    collect::<MoveSource>(&mut list);
    collect::<MoveSourceRequest>(&mut list);
    collect::<MoveFetchRequest>(&mut list);
    collect::<MoveImportRequest>(&mut list);
    let mut map = Map::new();
    for (name, schema) in list {
        map.entry(name).or_insert_with(|| serde_json::to_value(schema).unwrap_or(Value::Null));
    }
    map
}

/// (method, path, summary, request schema, response schema, step-up)
type Route = (&'static str, &'static str, &'static str, Option<&'static str>, &'static str, bool);

const ROUTES: &[Route] = &[
    ("get", "/api/v1/info", "Version, helper state, session and NAS facts", None, "Info", false),
    ("get", "/api/v1/templates", "Templates sized for this NAS", None, "TemplateInfo[]", false),
    (
        "post",
        "/api/v1/validate",
        "Check a profile; with `?instance=` as a new target, which may keep what the installation has already",
        Some("Profile"),
        "Validation",
        false,
    ),
    ("get", "/api/v1/instances", "Known installations", None, "InstanceSummary[]", false),
    (
        "post",
        "/api/v1/instances/discover",
        "Find installations (job); optionally also in a named folder",
        Some("DiscoverRequest"),
        "Job",
        false,
    ),
    ("get", "/api/v1/instances/{id}", "One installation with findings", None, "InstanceDetail", false),
    ("post", "/api/v1/instances/{id}/check", "Check again (job); `?deep=true` includes slow checks", None, "Job", false),
    (
        "post",
        "/api/v1/instances/{id}/adopt",
        "Make the current state the wanted state; `?template=recommended` takes the template's values for the installation's structure",
        None,
        "Profile",
        false,
    ),
    ("get", "/api/v1/instances/{id}/profile", "The wanted state", None, "Profile", false),
    (
        "post",
        "/api/v1/instances/{id}/keep",
        "Keep the current value of a setting; it is not offered as an improvement again until the recommendation changes",
        Some("KeepRequest"),
        "object",
        false,
    ),
    (
        "post",
        "/api/v1/instances/{id}/logs/seen",
        "Mark log messages as done: entries up to now count no more; the log files stay as they are",
        Some("LogSeenRequest"),
        "object",
        false,
    ),
    (
        "get",
        "/api/v1/instances/{id}/logs/files",
        "The logs the viewer can open: Nextcloud's, its copies and the web server's",
        None,
        "LogFiles",
        false,
    ),
    (
        "post",
        "/api/v1/instances/{id}/logs/read",
        "One page of a log, the newest entry first; `names` shows names and addresses and needs the password again",
        Some("LogReadRequest"),
        "LogPage",
        false,
    ),
    (
        "post",
        "/api/v1/instances/{id}/logs/clear",
        "Empty Nextcloud's log, with `backup` after a packed copy next to it (job)",
        Some("LogClearRequest"),
        "Job",
        true,
    ),
    ("delete", "/api/v1/instances/{id}/logs/copies/{name}", "Delete a copy of Nextcloud's log", None, "object", true),
    ("get", "/api/v1/instances/{id}/settings", "Current value, target and recommendation of each setting", None, "SettingsReport", false),
    ("put", "/api/v1/instances/{id}/profile", "Save the wanted state (validated)", Some("Profile"), "Validation", false),
    ("post", "/api/v1/instances/{id}/plan", "Compute the changes for findings or a profile", Some("PlanRequest"), "Plan", false),
    ("post", "/api/v1/instances/{id}/apply", "Apply a plan (job)", Some("ApplyRequest"), "Job", true),
    ("get", "/api/v1/instances/{id}/update", "Update information", None, "UpdateInfo", false),
    ("post", "/api/v1/instances/{id}/update", "Update Nextcloud (job)", Some("UpdateRequest"), "Job", true),
    ("get", "/api/v1/instances/{id}/backups", "Backups made before changes", None, "Backup[]", false),
    ("post", "/api/v1/instances/{id}/restore", "Restore a backup (job)", None, "Job", true),
    (
        "get",
        "/api/v1/instances/{id}/move-packages",
        "Move packages of the installation and whether they are complete",
        None,
        "MovePackage[]",
        false,
    ),
    (
        "post",
        "/api/v1/instances/{id}/move-packages",
        "Make a move package (job): everything but the data folder, encrypted with the passphrase; the installation keeps running",
        Some("MoveExportRequest"),
        "Job",
        true,
    ),
    ("delete", "/api/v1/instances/{id}/move-packages/{name}", "Remove a move package", None, "object", true),
    (
        "post",
        "/api/v1/instances/{id}/move-back",
        "After a final state: maintenance mode off and the background job tasks on again here; the installation is not moved any more",
        None,
        "object",
        true,
    ),
    (
        "get",
        "/api/v1/instances/{id}/move-packages/{name}/files/{file}",
        "A piece of a package file (`?offset=`; up to 4 MiB, base64): the encrypted parts and the manifest",
        None,
        "MoveChunk",
        false,
    ),
    ("get", "/api/v1/instances/{id}/backup-plan", "The regular configuration backup and how it went", None, "BackupPlanState", false),
    (
        "put",
        "/api/v1/instances/{id}/backup-plan",
        "Set the regular configuration backup: a move package every few days, encrypted for a public key",
        Some("BackupPlan"),
        "BackupPlanState",
        true,
    ),
    ("delete", "/api/v1/instances/{id}/backup-plan", "End the regular backup; backups made so far stay", None, "object", true),
    ("post", "/api/v1/instances/{id}/backup-plan/run", "Make a backup by the plan now (job)", None, "Job", true),
    ("post", "/api/v1/instances/{id}/move-discard", "Remove a trial import, never the data folder (job)", None, "Job", true),
    ("get", "/api/v1/move/unfinished", "Trial imports that stopped before they were finished", None, "MoveUnfinished[]", false),
    (
        "post",
        "/api/v1/move/unfinished/discard",
        "Remove what a stopped import made, never the data folder (job)",
        Some("MoveDiscardRequest"),
        "Job",
        true,
    ),
    ("post", "/api/v1/move/key", "A new key pair for regular backups (never stored)", None, "MoveKey", false),
    ("post", "/api/v1/move/passphrase", "A random passphrase for a move package (never stored)", None, "MovePassphrase", false),
    ("get", "/api/v1/move/received", "Move packages fetched from another NAS", None, "MovePackage[]", false),
    (
        "post",
        "/api/v1/move/import",
        "Set the installation up from a move package (job): a trial stays in maintenance mode, a final state goes online",
        Some("MoveImportRequest"),
        "Job",
        true,
    ),
    ("get", "/api/v1/move/sources", "Old NAS this NAS is paired with for a move", None, "MoveSource[]", false),
    (
        "post",
        "/api/v1/move/sources",
        "Pair with an old NAS by its pairing code (its certificate is pinned, a key of this NAS is made)",
        Some("MoveSourceRequest"),
        "MoveSource",
        true,
    ),
    ("delete", "/api/v1/move/sources/{id}", "Forget an old NAS; it is asked to revoke the pairing", None, "object", true),
    ("get", "/api/v1/move/sources/{id}/instances", "Installations of the old NAS", None, "InstanceSummary[]", false),
    ("get", "/api/v1/move/sources/{id}/instances/{inst}/move-packages", "Move packages on the old NAS", None, "MovePackage[]", false),
    (
        "post",
        "/api/v1/move/sources/{id}/instances/{inst}/move-packages",
        "Make a package on the old NAS (its job; needs the old NAS's password confirmation first)",
        Some("MoveExportRequest"),
        "Job",
        false,
    ),
    (
        "post",
        "/api/v1/move/sources/{id}/step-up",
        "Confirm the password on the old NAS (passed through, not stored)",
        Some("StepUpRequest"),
        "StepUpAnswer",
        false,
    ),
    ("get", "/api/v1/move/sources/{id}/jobs/{job}", "A job on the old NAS", None, "Job", false),
    (
        "post",
        "/api/v1/move/sources/{id}/fetch",
        "Copy a package from the old NAS to this one (job; resumes where it stopped)",
        Some("MoveFetchRequest"),
        "Job",
        true,
    ),
    (
        "post",
        "/api/v1/move/inspect",
        "Check a move package on this NAS (job; the result is a MoveInspection without secrets); nothing changes",
        Some("MoveInspectRequest"),
        "Job",
        false,
    ),
    ("post", "/api/v1/install", "Install a new Nextcloud (job)", Some("InstallRequest"), "Job", true),
    ("get", "/api/v1/jobs", "Recent jobs", None, "Job[]", false),
    ("get", "/api/v1/jobs/{id}", "One job with its steps", None, "Job", false),
    ("post", "/api/v1/jobs/{id}/resume", "Resume a paused or failed job", None, "Job", false),
    ("post", "/api/v1/jobs/{id}/cancel", "Cancel after the current step", None, "Job", false),
    ("get", "/api/v1/audit", "Audit log, newest first", None, "AuditEntry[]", false),
    ("get", "/api/v1/devices", "Paired devices", None, "Device[]", false),
    ("get", "/api/v1/connection", "Addresses of this NAS for apps: local network first, then internet", None, "ConnectionInfo", false),
    ("get", "/api/v1/push", "Messages on the calling device, and the key of this NAS for them", None, "PushInfo", false),
    ("put", "/api/v1/push", "Switch messages on for the calling device", Some("PushRequest"), "PushInfo", false),
    ("delete", "/api/v1/push", "Switch messages off for the calling device", None, "PushInfo", false),
    ("post", "/api/v1/push/test", "Send the calling device a test message", None, "PushInfo", false),
    ("post", "/api/v1/push/check", "Ask whether the calling device can still be nudged (it shows nothing)", None, "PushInfo", false),
    ("get", "/api/v1/messages", "Messages after the id in `after`, oldest first", None, "Message[]", false),
    ("post", "/api/v1/devices/pairing", "A one-time pairing code (DSM session only)", None, "PairingOffer", true),
    ("delete", "/api/v1/devices/{id}", "Revoke a device", None, "object", false),
    ("post", "/api/v1/pair", "Pair a device with a code (no sign-in)", Some("PairRequest"), "PairAnswer", false),
    ("post", "/api/v1/auth/step-up", "Confirm the DSM password (and 2-step code)", Some("StepUpRequest"), "StepUpAnswer", false),
    ("get", "/api/v1/settings", "Settings of the manager", None, "Settings", false),
    ("put", "/api/v1/settings", "Change settings (step-up to switch remote access on)", Some("Settings"), "Settings", false),
    ("get", "/api/v1/helper", "State of the root helper", None, "HelperStatus", false),
    ("get", "/api/v1/helper/task", "Script for the helper's DSM task", None, "HelperTask", false),
    ("post", "/api/v1/helper/restart", "Ask the running helper task to end (after saving a new script)", None, "object", false),
    ("get", "/api/v1/redis", "Redis servers on the NAS and which ones Nextcloud may use", None, "RedisSources", false),
    ("put", "/api/v1/redis/password", "Store the password of an external Redis", Some("RedisPassword"), "object", true),
    ("post", "/api/v1/package-sources/synocommunity", "Add SynoCommunity to Package Center's package sources", None, "object", true),
    ("get", "/api/v1/diagnostics", "Diagnostic reports", None, "DiagnosticReport[]", false),
    ("post", "/api/v1/diagnostics", "Make an anonymized diagnostic report (job)", None, "Job", false),
    ("get", "/api/v1/diagnostics/{file}", "Download a report (application/gzip)", None, "binary", false),
    ("get", "/api/v1/drift", "Last drift check", None, "DriftReport", false),
    ("post", "/api/v1/drift", "Run the drift check now (job)", None, "Job", false),
];

fn schema_ref(name: &str) -> Value {
    match name {
        "object" => json!({ "type": "object" }),
        "binary" => json!({ "type": "string", "format": "binary" }),
        n if n.ends_with("[]") => json!({ "type": "array", "items": { "$ref": format!("#/components/schemas/{}", &n[..n.len() - 2]) } }),
        n => json!({ "$ref": format!("#/components/schemas/{n}") }),
    }
}

/// The whole document.
pub fn document() -> Value {
    let mut paths = Map::new();
    for (method, path, summary, request, response, step_up) in ROUTES {
        let content_type = if *response == "binary" { "application/gzip" } else { "application/json" };
        let mut content = Map::new();
        content.insert(content_type.into(), json!({ "schema": schema_ref(response) }));
        let mut op = json!({
            "summary": summary,
            "responses": {
                "200": { "description": "OK", "content": content },
                "default": { "description": "Error", "content": { "application/json": { "schema": schema_ref("ApiError") } } },
            },
        });
        if let Some(req) = request {
            op["requestBody"] = json!({ "required": true, "content": { "application/json": { "schema": schema_ref(req) } } });
        }
        let params: Vec<Value> = path
            .split('/')
            .filter_map(|p| p.strip_prefix('{').and_then(|p| p.strip_suffix('}')))
            .map(|name| json!({ "name": name, "in": "path", "required": true, "schema": { "type": "string" } }))
            .collect();
        if !params.is_empty() {
            op["parameters"] = Value::Array(params);
        }
        if *path == "/api/v1/pair" {
            op["security"] = json!([]);
        }
        if *step_up {
            op["x-ncm-step-up"] = json!(true);
        }
        let entry = paths.entry((*path).to_string()).or_insert_with(|| json!({}));
        entry[*method] = op;
    }
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Manager for Nextcloud API",
            "version": format!("{}.{}", ncm_api::API_VERSION, ncm_api::API_MINOR),
            "license": { "name": "GPL-3.0-or-later" },
            "description": "Agent API of Manager for Nextcloud. Reached only through DSM's own HTTPS port at /webman/3rdparty/NCManager/api.cgi/<path>. Requests carry either a DSM session (cookie `id` and header `X-SYNO-TOKEN`, administrators only) or the signature of a paired device (headers x-ncm-device, x-ncm-time, x-ncm-nonce, x-ncm-signature over the canonical request). Every request needs the header `x-ncm-client`. The gateway always answers HTTP 200; the real status is in the header `x-ncm-status`.",
        },
        "paths": paths,
        "components": { "schemas": schemas() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reference_resolves() {
        let doc = document();
        let schemas = doc["components"]["schemas"].as_object().unwrap().clone();
        let text = doc.to_string();
        for part in text.split("#/components/schemas/").skip(1) {
            let name: String = part.chars().take_while(|c| *c != '"').collect();
            assert!(schemas.contains_key(&name), "missing schema {name}");
        }
    }

    #[test]
    fn checked_in_file_is_current() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/openapi.json");
        let current = serde_json::to_string_pretty(&document()).unwrap() + "\n";
        match std::fs::read_to_string(path) {
            Ok(file) => assert_eq!(file, current, "run `cargo run -p ncm-agent -- openapi > docs/openapi.json`"),
            Err(_) => panic!("docs/openapi.json missing"),
        }
    }
}
