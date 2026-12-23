//! The agent's shared state.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use ncm_api::Job;
use ncm_core::protocol::Request;
use serde::{Deserialize, Serialize};

use crate::auth::{Attempts, Nonces, Pairings, RateLimit, StepUps};
use crate::helper_client::HelperError;
use crate::state::{DeviceStore, Paths, Store};

/// How the agent reaches the root helper; tests use a simulated NAS.
pub trait HelperApi: Send + Sync {
    fn call(&self, request: &Request, timeout: Duration) -> Result<serde_json::Value, HelperError>;
}

/// The real helper behind its socket.
pub struct SocketHelper;

impl HelperApi for SocketHelper {
    fn call(&self, request: &Request, timeout: Duration) -> Result<serde_json::Value, HelperError> {
        crate::helper_client::call(request, timeout)
    }
}

/// How the agent checks DSM passwords; tests use a fake.
pub trait PasswordCheck: Send + Sync {
    fn check(&self, user: &str, password: &str, otp: Option<&str>) -> crate::localdsm::Check;
}

pub struct DsmPasswordCheck;

impl PasswordCheck for DsmPasswordCheck {
    fn check(&self, user: &str, password: &str, otp: Option<&str>) -> crate::localdsm::Check {
        crate::localdsm::check_password(user, password, otp)
    }
}

/// A computed plan, kept until it is applied or too old.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredPlan {
    pub plan: ncm_api::Plan,
    pub steps: Vec<ncm_core::plan::Step>,
    pub user: String,
    /// The profile the plan brings the installation to; stored once the
    /// plan is applied.
    #[serde(default)]
    pub profile: Option<ncm_api::Profile>,
}

pub struct App {
    pub paths: Paths,
    pub store: Store,
    pub devices: Mutex<DeviceStore>,
    pub nonces: Nonces,
    pub rate: RateLimit,
    pub attempts: Attempts,
    pub step_ups: StepUps,
    pub pairings: Pairings,
    pub jobs: Mutex<BTreeMap<String, Job>>,
    pub plans: Mutex<BTreeMap<String, StoredPlan>>,
    pub helper: Box<dyn HelperApi>,
    pub passwords: Box<dyn PasswordCheck>,
    /// Address of the API for pairing codes, e.g. `https://nas.example.com:5001/webman/3rdparty/NCManager/api.cgi`.
    pub public_url: Mutex<String>,
    /// Tests only: an old NAS of a move may be a local HTTP mock without a
    /// pinned certificate. Always off in the package.
    pub allow_http_sources: bool,
    /// Sends nudges to devices; tests count them.
    pub nudge: Box<dyn crate::push::Nudge>,
    pub push_lock: Mutex<()>,
}

impl App {
    pub fn new(paths: Paths, helper: Box<dyn HelperApi>, passwords: Box<dyn PasswordCheck>) -> Self {
        let _ = paths.create();
        let store = Store::open(&paths.state());
        let devices = DeviceStore::load(&paths.devices());
        let jobs = crate::jobs::load_all(&paths);
        Self {
            store,
            devices: Mutex::new(devices),
            nonces: Nonces::default(),
            rate: RateLimit::new(20.0, 60.0),
            attempts: Attempts::default(),
            step_ups: StepUps::default(),
            pairings: Pairings::default(),
            jobs: Mutex::new(jobs),
            plans: Mutex::new(BTreeMap::new()),
            helper,
            passwords,
            public_url: Mutex::new(String::new()),
            allow_http_sources: false,
            nudge: Box::new(crate::push::CurlNudge),
            push_lock: Mutex::new(()),
            paths,
        }
    }

    /// Calls the helper with the usual time limit for the request.
    pub fn ask(&self, request: &Request) -> Result<serde_json::Value, HelperError> {
        let seconds = match request {
            Request::Ping
            | Request::ReadFile { .. }
            | Request::ReadBlock { .. }
            | Request::EnsureSecret { .. }
            | Request::SetSecret { .. } => 30,
            // A little longer than the helper's own limit, so the helper
            // always answers first.
            Request::Updater { .. }
            | Request::Occ { .. }
            | Request::DumpDatabase { .. }
            | Request::MoveExport { .. }
            // A big database or program folder takes as long on the way in.
            | Request::MoveImport { .. }
            | Request::MoveDiscard { .. }
            | Request::LogClear { .. }
            | Request::MoveInspect { .. } => ncm_core::protocol::LONG_WORK_SECONDS + 600,
            Request::FetchNextcloud { .. } | Request::Compose { .. } | Request::ServiceApply { .. } => 3900,
            // Several questions to Docker Hub, each with a limit of its own.
            Request::ImageTags { .. } => 200,
            Request::Diagnostics | Request::Observe { deep: true, .. } => 1200,
            _ => 600,
        };
        self.helper.call(request, Duration::from_secs(seconds))
    }
}
