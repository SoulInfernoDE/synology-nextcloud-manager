// A typed client of the agent API over an exchangeable transport: the DSM
// window (fetch to api.cgi), the Tauri apps (Rust client crate) or sample data.

import type * as T from './types';

export interface RawResponse {
  status: number;
  body: unknown;
}

/** The device an app runs on. */
export interface ThisDevice {
  /** Id of its pairing; `null`: signed in with a DSM account only. */
  id: string | null;
  /** Why pairing it at the sign-in did not work (a locale key). */
  problem: string | null;
  /** The name it suggests for itself. */
  name(): Promise<string>;
  /** Redeems a pairing code for itself. */
  pair(code: string, name: string): Promise<void>;
  /** Messages of the manager on this device. */
  messages: DeviceMessages;
}

/** Messages on the device an app runs on. */
export interface DeviceMessages {
  state(): Promise<{
    supported: boolean;
    available: boolean;
    active: boolean;
    allowed: boolean;
  }>;
  on(): Promise<void>;
  off(): Promise<void>;
  test(): Promise<void>;
}

/** How requests reach the agent. */
export interface Transport {
  /** Version of the app, where it is not part of the package on the NAS. */
  readonly version?: string;
  readonly kind: 'dsm' | 'app' | 'demo';
  request(method: string, path: string, body?: unknown): Promise<RawResponse>;
  /** Downloads a file (e.g. a diagnostic report) and lets the user save it. */
  download(path: string, fileName: string): Promise<void>;
  /** A file's bytes, to show it. */
  bytes(path: string): Promise<Uint8Array>;
  /** Creates the helper's DSM task (needs the DSM password). */
  createHelperTask?(task: T.HelperTask, password: string, otp?: string): Promise<void>;
  /** The pairing of the device this runs on (apps). */
  readonly pairing?: ThisDevice;
}

export class ApiFailure extends Error {
  constructor(
    public readonly status: number,
    public readonly error: T.ApiError,
  ) {
    super(error.code);
  }
}

export class Api {
  constructor(public readonly transport: Transport) {}

  private async call<R>(method: string, path: string, body?: unknown): Promise<R> {
    const res = await this.transport.request(method, path, body);
    if (res.status < 200 || res.status >= 300) {
      const err = (res.body ?? {}) as Partial<T.ApiError>;
      throw new ApiFailure(res.status, {
        code: err.code ?? 'generic',
        message: err.message ?? 'error-generic',
        args: err.args,
      });
    }
    return res.body as R;
  }

  info = () => this.call<T.Info>('GET', '/api/v1/info');
  templates = () => this.call<T.TemplateInfo[]>('GET', '/api/v1/templates');
  /** With an installation: problems it has already stop nothing. */
  validate = (p: T.Profile, instance?: string) =>
    this.call<T.Validation>(
      'POST',
      `/api/v1/validate${instance ? `?instance=${encodeURIComponent(instance)}` : ''}`,
      p,
    );
  instances = () => this.call<T.InstanceSummary[]>('GET', '/api/v1/instances');
  discover = (path?: string) =>
    this.call<T.Job>('POST', '/api/v1/instances/discover', path ? { path } : undefined);
  keep = (id: string, key: string) =>
    this.call<unknown>('POST', `/api/v1/instances/${id}/keep`, { key });
  /** Marks a log message (all without `key`) as done, or shows all again. */
  logsSeen = (id: string, seen: boolean, key: string | null = null) =>
    this.call<unknown>('POST', `/api/v1/instances/${id}/logs/seen`, { key, seen });
  logFiles = (id: string) =>
    this.call<{ files: T.LogFile[]; problem: string }>('GET', `/api/v1/instances/${id}/logs/files`);
  /** A page of a log; with `names` nothing is masked (needs the step-up). */
  logRead = (id: string, request: T.LogReadRequest) =>
    this.call<T.LogPage>('POST', `/api/v1/instances/${id}/logs/read`, request);
  logClear = (id: string, backup: boolean) =>
    this.call<T.Job>('POST', `/api/v1/instances/${id}/logs/clear`, { backup });
  logDelete = (id: string, name: string) =>
    this.call<unknown>('DELETE', `/api/v1/instances/${id}/logs/copies/${encodeURIComponent(name)}`);
  instance = (id: string) => this.call<T.InstanceDetail>('GET', `/api/v1/instances/${id}`);
  check = (id: string, deep = false) =>
    this.call<T.Job>('POST', `/api/v1/instances/${id}/check${deep ? '?deep=true' : ''}`);
  adopt = (id: string, template?: T.TemplateId) =>
    this.call<T.Profile>(
      'POST',
      `/api/v1/instances/${id}/adopt${template ? `?template=${template}` : ''}`,
    );
  saveProfile = (id: string, p: T.Profile) =>
    this.call<T.Validation>('PUT', `/api/v1/instances/${id}/profile`, p);
  plan = (
    id: string,
    findings: string[],
    profile?: T.Profile,
    areas?: T.SettingsArea[],
    ownPhpProfile = false,
    only?: string[],
  ) =>
    this.call<T.Plan>('POST', `/api/v1/instances/${id}/plan`, {
      findings,
      profile: profile ?? null,
      areas: areas ?? [],
      own_php_profile: ownPhpProfile,
      only: only ?? [],
    });
  redis = () => this.call<T.RedisSources>('GET', '/api/v1/redis');
  settingsReport = (id: string) =>
    this.call<T.SettingsReport>('GET', `/api/v1/instances/${id}/settings`);
  redisPassword = (password: string) =>
    this.call<unknown>('PUT', '/api/v1/redis/password', { password });
  addSynoCommunity = () =>
    this.call<{ added: boolean }>('POST', '/api/v1/package-sources/synocommunity');
  apply = (id: string, plan: string) =>
    this.call<T.Job>('POST', `/api/v1/instances/${id}/apply`, { plan });
  updateInfo = (id: string) => this.call<T.UpdateInfo>('GET', `/api/v1/instances/${id}/update`);
  update = (id: string, backupDatabase: boolean, services = false) =>
    this.call<T.Job>('POST', `/api/v1/instances/${id}/update`, {
      target_major: null,
      backup_database: backupDatabase,
      services,
    });
  backups = (id: string) => this.call<T.Backup[]>('GET', `/api/v1/instances/${id}/backups`);
  restore = (id: string, backup: string) =>
    this.call<T.Job>('POST', `/api/v1/instances/${id}/restore`, { backup });
  movePackages = (id: string) =>
    this.call<T.MovePackage[]>('GET', `/api/v1/instances/${id}/move-packages`);
  moveExport = (id: string, targetDir: string, passphrase: string, finalState = false) =>
    this.call<T.Job>('POST', `/api/v1/instances/${id}/move-packages`, {
      target_dir: targetDir,
      passphrase,
      final_state: finalState,
    });
  moveDiscard = (id: string) => this.call<T.Job>('POST', `/api/v1/instances/${id}/move-discard`);
  moveUnfinished = () => this.call<T.MoveUnfinished[]>('GET', '/api/v1/move/unfinished');
  discardUnfinished = (path: string) =>
    this.call<T.Job>('POST', '/api/v1/move/unfinished/discard', { path });
  moveBack = (id: string) => this.call<unknown>('POST', `/api/v1/instances/${id}/move-back`);
  deleteMovePackage = (id: string, name: string) =>
    this.call<unknown>('DELETE', `/api/v1/instances/${id}/move-packages/${name}`);
  backupPlan = (id: string) =>
    this.call<T.BackupPlanState>('GET', `/api/v1/instances/${id}/backup-plan`);
  setBackupPlan = (id: string, plan: T.BackupPlan) =>
    this.call<T.BackupPlanState>('PUT', `/api/v1/instances/${id}/backup-plan`, plan);
  deleteBackupPlan = (id: string) =>
    this.call<unknown>('DELETE', `/api/v1/instances/${id}/backup-plan`);
  runBackupPlan = (id: string) =>
    this.call<T.Job>('POST', `/api/v1/instances/${id}/backup-plan/run`);
  moveKey = () => this.call<T.MoveKey>('POST', '/api/v1/move/key');
  movePassphrase = () => this.call<{ passphrase: string }>('POST', '/api/v1/move/passphrase');
  moveInspect = (dir: string, passphrase: string, pathMap: Record<string, string> = {}) =>
    this.call<T.Job>('POST', '/api/v1/move/inspect', { dir, passphrase, path_map: pathMap });
  moveReceived = () => this.call<T.MovePackage[]>('GET', '/api/v1/move/received');
  moveImport = (
    dir: string,
    passphrase: string,
    pathMap: Record<string, string> = {},
    databaseRootPassword = '',
  ) =>
    this.call<T.Job>('POST', '/api/v1/move/import', {
      dir,
      passphrase,
      path_map: pathMap,
      database_root_password: databaseRootPassword,
    });
  moveSources = () => this.call<T.MoveSource[]>('GET', '/api/v1/move/sources');
  moveSourceAdd = (pairing: string) =>
    this.call<T.MoveSource>('POST', '/api/v1/move/sources', { pairing });
  moveSourceRemove = (id: string) => this.call<unknown>('DELETE', `/api/v1/move/sources/${id}`);
  moveSourceInstances = (id: string) =>
    this.call<T.InstanceSummary[]>('GET', `/api/v1/move/sources/${id}/instances`);
  moveSourcePackages = (id: string, instance: string) =>
    this.call<T.MovePackage[]>(
      'GET',
      `/api/v1/move/sources/${id}/instances/${instance}/move-packages`,
    );
  moveSourceStepUp = (id: string, password: string, otp: string | null) =>
    this.call<unknown>('POST', `/api/v1/move/sources/${id}/step-up`, { password, otp });
  moveSourceExport = (
    id: string,
    instance: string,
    targetDir: string,
    passphrase: string,
    finalState = false,
  ) =>
    this.call<T.Job>('POST', `/api/v1/move/sources/${id}/instances/${instance}/move-packages`, {
      target_dir: targetDir,
      passphrase,
      final_state: finalState,
    });
  moveSourceJob = (id: string, job: string) =>
    this.call<T.Job>('GET', `/api/v1/move/sources/${id}/jobs/${job}`);
  moveFetch = (id: string, instance: string, name: string, targetDir: string) =>
    this.call<T.Job>('POST', `/api/v1/move/sources/${id}/fetch`, {
      instance,
      name,
      target_dir: targetDir,
    });
  install = (req: {
    profile: T.Profile;
    admin_user: string;
    admin_password: string;
    admin_email: string | null;
  }) => this.call<T.Job>('POST', '/api/v1/install', req);
  jobs = () => this.call<T.Job[]>('GET', '/api/v1/jobs');
  job = (id: string) => this.call<T.Job>('GET', `/api/v1/jobs/${id}`);
  resume = (id: string) => this.call<T.Job>('POST', `/api/v1/jobs/${id}/resume`);
  cancel = (id: string) => this.call<T.Job>('POST', `/api/v1/jobs/${id}/cancel`);
  audit = () => this.call<T.AuditEntry[]>('GET', '/api/v1/audit');
  devices = () => this.call<T.Device[]>('GET', '/api/v1/devices');
  pairing = () => this.call<T.PairingOffer>('POST', '/api/v1/devices/pairing');
  revoke = (id: string) => this.call<unknown>('DELETE', `/api/v1/devices/${id}`);
  stepUp = (password: string, otp?: string) =>
    this.call<{ until: number }>('POST', '/api/v1/auth/step-up', { password, otp: otp || null });
  settings = () => this.call<T.Settings>('GET', '/api/v1/settings');
  saveSettings = (s: T.Settings) => this.call<T.Settings>('PUT', '/api/v1/settings', s);
  helperTask = () => this.call<T.HelperTask>('GET', '/api/v1/helper/task');
  helperRestart = () => this.call<unknown>('POST', '/api/v1/helper/restart');
  reports = () => this.call<T.DiagnosticReport[]>('GET', '/api/v1/diagnostics');
  diagnostics = () => this.call<T.Job>('POST', '/api/v1/diagnostics');
  drift = () => this.call<T.DriftReport | null>('GET', '/api/v1/drift');
  driftNow = () => this.call<T.Job>('POST', '/api/v1/drift');
  downloadReport = (file: string) =>
    this.transport.download(`/api/v1/diagnostics/${encodeURIComponent(file)}`, file);

  readReport = (file: string) =>
    this.transport.bytes(`/api/v1/diagnostics/${encodeURIComponent(file)}`);

  /** Polls a job until it is finished; `onUpdate` sees every state. */
  async follow(id: string, onUpdate: (job: T.Job) => void, interval = 1200): Promise<T.Job> {
    for (;;) {
      const job = await this.job(id);
      onUpdate(job);
      if (['done', 'failed', 'cancelled', 'paused'].includes(job.state)) return job;
      await new Promise((r) => setTimeout(r, interval));
    }
  }
}
