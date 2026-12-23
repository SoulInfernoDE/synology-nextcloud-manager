//! Long operations as jobs: a list of steps, saved after every step, so a
//! job that stopped (error, restart of the agent) can be resumed at the
//! step where it stopped.

use std::collections::BTreeMap;
use std::sync::Arc;

use ncm_api::{ApiError, InstallRequest, Job, JobState, JobStep, StepState, UpdateRequest};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::state::{Paths, write_atomic};

/// What a job does; stored next to the job for resuming.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Spec {
    Discover {
        /// Folders to look at besides the usual places.
        #[serde(default)]
        roots: Vec<String>,
    },
    Check {
        instance: String,
        deep: bool,
    },
    Apply {
        instance: String,
        plan: String,
    },
    Restore {
        instance: String,
        backup: String,
    },
    Update {
        instance: String,
        request: UpdateRequest,
    },
    /// The admin password is not stored: an interrupted installation is
    /// resumed with a random password that the user changes in Nextcloud.
    Install {
        request: Box<InstallRequest>,
    },
    Diagnostics,
    Drift,
    /// The passphrase is not stored: an interrupted package is made anew.
    MoveExport {
        instance: String,
        target_dir: String,
        #[serde(default)]
        passphrase: String,
        #[serde(default)]
        final_state: bool,
    },
    /// Remove a trial import.
    MoveDiscard {
        instance: String,
    },
    /// Remove what a trial import that stopped halfway made.
    MoveDiscardUnfinished {
        import: ncm_api::MoveUnfinished,
    },
    /// Empty Nextcloud's log.
    LogClear {
        instance: String,
        backup: bool,
    },
    /// One regular configuration backup by the installation's plan.
    ConfigBackup {
        instance: String,
    },
    /// Check a move package on this NAS; the passphrase is not stored.
    MoveInspect {
        dir: String,
        #[serde(default)]
        passphrase: String,
        #[serde(default)]
        path_map: ncm_core::movepkg::PathMap,
    },
    /// Set an installation up from a move package; the passphrase is not
    /// stored, a stopped import is started again (it goes on over what an
    /// earlier import of the same webroot made).
    MoveImport {
        dir: String,
        #[serde(default)]
        passphrase: String,
        #[serde(default)]
        path_map: ncm_core::movepkg::PathMap,
        /// Not stored either.
        #[serde(default)]
        database_root_password: String,
    },
    /// Copy a move package from a paired old NAS; resumes where it stopped.
    MoveFetch {
        source: String,
        instance: String,
        name: String,
        target_dir: String,
    },
}

impl Spec {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Discover { .. } => "discover",
            Self::Check { .. } => "check",
            Self::Apply { .. } => "apply",
            Self::Restore { .. } => "restore",
            Self::Update { .. } => "update",
            Self::Install { .. } => "install",
            Self::Diagnostics => "diagnostics",
            Self::Drift => "drift",
            Self::MoveExport { .. } => "move-export",
            Self::ConfigBackup { .. } => "config-backup",
            Self::LogClear { .. } => "log-clear",
            Self::MoveDiscard { .. } | Self::MoveDiscardUnfinished { .. } => "move-discard",
            Self::MoveInspect { .. } => "move-inspect",
            Self::MoveFetch { .. } => "move-fetch",
            Self::MoveImport { .. } => "move-import",
        }
    }

    pub fn instance(&self) -> Option<String> {
        match self {
            Self::Check { instance, .. }
            | Self::Apply { instance, .. }
            | Self::Restore { instance, .. }
            | Self::Update { instance, .. }
            | Self::ConfigBackup { instance }
            | Self::LogClear { instance, .. }
            | Self::MoveDiscard { instance }
            | Self::MoveExport { instance, .. } => Some(instance.clone()),
            _ => None,
        }
    }

    /// A copy without secrets for the disk.
    fn stored(&self) -> Self {
        match self {
            Self::Install { request } => {
                let mut r = request.clone();
                r.admin_password = String::new();
                Self::Install { request: r }
            }
            Self::MoveExport { instance, target_dir, final_state, .. } => Self::MoveExport {
                instance: instance.clone(),
                target_dir: target_dir.clone(),
                passphrase: String::new(),
                final_state: *final_state,
            },
            Self::MoveInspect { dir, path_map, .. } => {
                Self::MoveInspect { dir: dir.clone(), passphrase: String::new(), path_map: path_map.clone() }
            }
            Self::MoveImport { dir, path_map, .. } => Self::MoveImport {
                dir: dir.clone(),
                passphrase: String::new(),
                path_map: path_map.clone(),
                database_root_password: String::new(),
            },
            other => other.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredJob {
    pub job: Job,
    pub spec: Spec,
}

fn job_path(paths: &Paths, id: &str) -> std::path::PathBuf {
    paths.jobs().join(format!("{id}.json"))
}

pub fn save(paths: &Paths, job: &Job, spec: &Spec) {
    let stored = StoredJob { job: job.clone(), spec: spec.stored() };
    if let Ok(bytes) = serde_json::to_vec_pretty(&stored) {
        let _ = write_atomic(&job_path(paths, &job.id), &bytes, 0o600);
    }
}

pub fn load_spec(paths: &Paths, id: &str) -> Option<Spec> {
    let bytes = std::fs::read(job_path(paths, id)).ok()?;
    serde_json::from_slice::<StoredJob>(&bytes).ok().map(|s| s.spec)
}

/// Jobs from disk; jobs that were running when the agent stopped are paused.
pub fn load_all(paths: &Paths) -> BTreeMap<String, Job> {
    let mut out = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(paths.jobs()) else { return out };
    let mut list: Vec<StoredJob> =
        entries.filter_map(Result::ok).filter_map(|e| serde_json::from_slice::<StoredJob>(&std::fs::read(e.path()).ok()?).ok()).collect();
    list.sort_by_key(|s| s.job.created_at);
    // Keep the 200 newest.
    let drop = list.len().saturating_sub(200);
    for old in list.drain(..drop) {
        let _ = std::fs::remove_file(job_path(paths, &old.job.id));
    }
    for mut s in list {
        if matches!(s.job.state, JobState::Running | JobState::Queued) {
            s.job.state = JobState::Paused;
            s.job.error = Some(ApiError::new("job-interrupted", "error-job-interrupted"));
            for step in &mut s.job.steps {
                if step.state == StepState::Running {
                    step.state = StepState::Failed;
                }
            }
            save(paths, &s.job, &s.spec);
        }
        out.insert(s.job.id.clone(), s.job);
    }
    out
}

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}-{}", ncm_core::now(), crate::auth::random_token(6).replace(['-', '_'], "x"))
}

pub fn step(key: &str) -> JobStep {
    JobStep { key: key.into(), args: BTreeMap::new(), state: StepState::Pending, log: String::new() }
}

/// Handle to a running job: updates are saved and visible at once.
pub struct Run {
    pub app: Arc<App>,
    pub id: String,
    pub spec: Spec,
}

impl Run {
    pub fn update(&self, f: impl FnOnce(&mut Job)) {
        let mut jobs = self.app.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(job) = jobs.get_mut(&self.id) {
            f(job);
            job.updated_at = ncm_core::now();
            save(&self.app.paths, job, &self.spec);
        }
    }

    pub fn job(&self) -> Option<Job> {
        self.app.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&self.id).cloned()
    }

    pub fn cancelled(&self) -> bool {
        self.job().is_some_and(|j| j.state == JobState::Cancelled)
    }

    /// Replaces the step list (before the first step runs).
    pub fn set_steps(&self, steps: Vec<JobStep>) {
        self.update(|j| j.steps = steps);
    }

    pub fn start_step(&self, i: usize) {
        self.update(|j| {
            if let Some(s) = j.steps.get_mut(i) {
                s.state = StepState::Running;
            }
        });
    }

    pub fn end_step(&self, i: usize, state: StepState, log: &str) {
        let log = ncm_core::secrets::mask_and_shorten(log, 4000);
        self.update(|j| {
            if let Some(s) = j.steps.get_mut(i) {
                s.state = state;
                s.log = log;
            }
        });
    }
}

/// Creates a job and starts it in the background.
pub fn start(app: &Arc<App>, spec: Spec, user: &str) -> Job {
    let now = ncm_core::now();
    let job = Job {
        id: new_id(spec.kind()),
        kind: spec.kind().into(),
        instance: spec.instance(),
        state: JobState::Queued,
        created_at: now,
        updated_at: now,
        user: user.into(),
        steps: Vec::new(),
        error: None,
        result: None,
    };
    save(&app.paths, &job, &spec);
    app.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(job.id.clone(), job.clone());
    launch(app, &job.id, spec);
    job
}

/// Runs (or resumes) a job on a worker thread.
pub fn launch(app: &Arc<App>, id: &str, spec: Spec) {
    let run = Run { app: Arc::clone(app), id: id.to_string(), spec };
    std::thread::spawn(move || {
        run.update(|j| {
            j.state = JobState::Running;
            j.error = None;
        });
        let outcome = crate::engine::run_job(&run);
        run.update(|j| match outcome {
            Ok(result) => {
                if j.state != JobState::Cancelled {
                    j.state = JobState::Done;
                }
                j.result = result;
            }
            Err(e) => {
                j.state = if e.code == "job-paused" { JobState::Paused } else { JobState::Failed };
                j.error = Some(e);
            }
        });
    });
}
