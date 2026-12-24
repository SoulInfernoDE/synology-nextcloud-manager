// Types of the agent API (version 1). The authoritative description is
// docs/openapi.json; only the fields the views use are listed here.

export type Severity = 'ok' | 'info' | 'warning' | 'critical';
export type Group = 'performance' | 'database' | 'security' | 'logs' | 'after_update' | 'expert';
export type Health = 'unknown' | 'good' | 'attention' | 'problem';
export type InstanceKind = 'native' | 'docker' | 'aio';
export type JobState = 'queued' | 'running' | 'paused' | 'done' | 'failed' | 'cancelled';
export type StepState = 'pending' | 'running' | 'done' | 'skipped' | 'failed';
export type HelperState = 'missing' | 'ready' | 'needs_approval' | 'not_running';
export type TemplateId = 'recommended' | 'lean' | 'many_users' | 'custom';

export type Args = Record<string, string>;

export interface ApiError {
  code: string;
  message: string;
  args?: Args;
}

export interface Settings {
  remote_access: boolean;
  drift_check_hours: number;
  device_lifetime_days: number;
  /** Address from the internet; `null`: DSM's own, empty: none. */
  internet_address?: string | null;
}

export interface SystemFacts {
  dsm_version: string;
  model: string;
  arch: string;
  memory_mb: number;
  cpu_cores: number;
  timezone: string;
  timezone_label?: string;
  timezone_group?: string[];
  php_versions: string[];
  web_station: boolean;
  container_manager: boolean;
  apache24: boolean;
  redis_package?: boolean;
  mariadb10_package?: boolean;
  interfaces: string[];
  volumes: {
    path: string;
    filesystem: string;
    free_bytes: number;
    total_bytes: number;
    ssd: boolean;
  }[];
  dsm_https_port?: number;
  external_address?: string;
}

export interface Info {
  version: string;
  api_version: number;
  api_minor: number;
  helper: {
    state: HelperState;
    version: string | null;
    last_seen: number | null;
    /** Package Center's wizard sets it up (package of SynoCommunity). */
    by_package?: boolean;
  };
  session: {
    user: string;
    mode: 'dsm_session' | 'device';
    step_up_until: number;
    language: string;
  };
  settings: Settings;
  system: SystemFacts;
}

export interface FindingCounts {
  critical: number;
  warning: number;
  info: number;
  ok: number;
}

export interface InstanceSummary {
  id: string;
  kind: InstanceKind;
  name: string;
  path: string;
  version: string | null;
  maintenance: boolean;
  adopted: boolean;
  health: Health;
  counts: FindingCounts;
  checked_at: number | null;
  moved_at?: number | null;
  trial?: boolean;
}

export interface Finding {
  id: string;
  group: Group;
  severity: Severity;
  title: string;
  args?: Args;
  current: string | null;
  wanted: string | null;
  fixable: boolean;
  needs_step_up: boolean;
  own_choice?: boolean;
  /** Settings this check is about; fixing takes their recommendation. */
  settings?: string[];
  /** What to do where the manager changes nothing itself. */
  guide?: Guide;
  /** Container of the user's own the manager can put the guide's values in. */
  own_service?: string;
}

export interface Guide {
  text: string;
  args?: Args;
  snippets?: { title: string; text: string }[];
  page?: string;
  /** Why the manager cannot put the lines in itself. */
  note?: string;
}

export interface LogGroup {
  source: string;
  kind: string;
  level: string;
  sample: string;
  count: number;
  last: number | null;
  harmless: boolean;
  first?: number | null;
  day?: number;
  key?: string;
  site?: '' | 'own' | 'other';
  old?: boolean;
}

export interface LogFile {
  /** `nextcloud`, `nginx`, `apache`, `php-fpm` or `copy:<file name>`. */
  id: string;
  kind: 'nextcloud' | 'rotated' | 'copy' | 'nginx' | 'apache' | 'php-fpm';
  size: number;
  modified: number;
}

export interface LogReadRequest {
  file: string;
  before?: number | null;
  level?: number;
  search?: string;
  names?: boolean;
}

export interface LogLine {
  time?: number | null;
  level: string;
  app: string;
  message: string;
  details: { name: string; value: string }[];
}

export interface LogPage {
  entries: LogLine[];
  next?: number | null;
}

/** A result of Nextcloud's own database checks: percent for
 * `Slow_query_ratio`, else per hour. */
export interface DatabaseAdvice {
  id: string;
  value: number;
  verdict: 'harmless' | 'high' | 'unindexed' | 'earlier' | 'slow' | 'waiting';
}

export interface Observed {
  nextcloud_version: string | null;
  php_version: string | null;
  maintenance: boolean;
  webroot: string;
  datadirectory: string | null;
  log: { groups: LogGroup[]; hidden?: number } | null;
  database: {
    kind: string;
    version: string | null;
    largest_tables: [string, number][];
    advice?: DatabaseAdvice[];
  } | null;
  redis: {
    version: string | null;
    used_memory: number | null;
    maxmemory: number | null;
    hit_rate: number | null;
  } | null;
  runtime: {
    opcache_used_percent: number | null;
    opcache_hit_rate: number | null;
    interned_used_percent: number | null;
    apcu_used_percent: number | null;
  } | null;
  web_service: {
    id: string;
    backend: string;
    php_profile: string | null;
    /** Roots of other Web Station services using the same PHP profile. */
    profile_shared_with?: string[];
  } | null;
  portal: { id: string; fqdn: string; https: boolean; hsts: boolean } | null;
  [key: string]: unknown;
}

// The profile is edited as a whole; its shape is defined by the agent.
export type Profile = Record<string, any>;

export type SettingsArea =
  'php' | 'nextcloud' | 'background_jobs' | 'redis' | 'database' | 'system';

export type Importance = 'advised' | 'useful' | 'optional';

export interface SettingState {
  key: string;
  area: SettingsArea;
  current: string | null;
  target: string;
  recommended: string;
  applied: boolean;
  own_choice: boolean;
  recommendation_changed: boolean;
  /** How much a difference from the recommendation matters. */
  importance: Importance;
  /** The current value is larger than the recommendation. */
  current_higher: boolean;
  /** A Nextcloud or PHP value an adoption kept unset. */
  unset_key?: string | null;
  /** The user keeps the current value. */
  kept: boolean;
  /** A single request may take more memory than the NAS has. */
  over_ram?: boolean;
  /** The installation has what is recommended already. */
  in_place?: boolean;
  /** For a part outside Nextcloud: the single values that differ. */
  differences?: Difference[];
  /** How to do it where the manager does not change this part itself. */
  guide?: Guide;
}

/** One value of a part outside Nextcloud that differs. */
export interface Difference {
  name: string;
  current: string | null;
  wanted: string;
  /** The file the value in effect comes from. */
  source?: string;
}

export interface SettingsReport {
  settings: SettingState[];
  not_applied: number;
  recommended: Profile;
  /** The manager may write the database's settings. */
  database_managed: boolean;
  /** The user's own database container, if the manager may be asked to set it. */
  database_own?: string | null;
  /** The target as `[mysqld]` lines for a database the user runs. */
  database_snippet: string;
}

export type RedisCandidateKind =
  | 'manager_container'
  | 'container'
  | 'package'
  | 'dsm_internal'
  | 'virtual_machine_manager'
  | 'other';

export interface RedisCandidate {
  kind: RedisCandidateKind;
  name: string;
  host: string;
  port: number;
  socket: string;
  usable: boolean;
  notes: string[];
  version: string | null;
  running: boolean;
  password_set: boolean;
  maxmemory: number | null;
  policy: string | null;
  /** Names of the installations that use it now. */
  used_by: string[];
  /** Compose project of a container. */
  project: string;
}

export interface RedisSources {
  candidates: RedisCandidate[];
  package_installed: boolean;
  /** SynoCommunity is a package source; null when DSM did not answer. */
  package_source: boolean | null;
}

export interface InstanceDetail {
  summary: InstanceSummary;
  observed: Observed | null;
  profile: Profile | null;
  findings: Finding[];
  project_managed?: boolean;
}

export interface Change {
  id: string;
  title: string;
  args?: Args;
  target: string;
  diff: string;
  /** Values in effect that are different afterwards. */
  values?: Difference[];
}

export interface Plan {
  id: string;
  instance: string;
  created_at: number;
  changes: Change[];
  warnings: string[];
  needs_step_up: boolean;
  maintenance: boolean;
}

export interface JobStep {
  key: string;
  args?: Args;
  state: StepState;
  log: string;
}

export interface Job {
  id: string;
  kind: string;
  instance: string | null;
  state: JobState;
  created_at: number;
  updated_at: number;
  user: string;
  steps: JobStep[];
  error: ApiError | null;
  result: Record<string, unknown> | null;
}

export interface ValidationIssue {
  field: string;
  severity: Severity;
  message: string;
  args?: Args;
}

export interface Validation {
  ok: boolean;
  issues: ValidationIssue[];
}

export interface TemplateInfo {
  id: TemplateId;
  title: string;
  description: string;
  profile: Profile;
}

export interface Backup {
  id: string;
  instance: string;
  created_at: number;
  reason: string;
  items: string[];
  restorable: boolean;
}

export interface MovePackage {
  name: string;
  dir: string;
  created_at: number;
  kind: 'trial' | 'final';
  size: number;
  nextcloud_version: string;
  exists: boolean;
  complete: boolean;
  scheduled?: boolean;
  public_key?: boolean;
}

export interface BackupPlan {
  enabled: boolean;
  target_dir: string;
  recipient: string;
  every_days: number;
  hour: number;
  keep: number;
}

export interface BackupPlanState {
  plan: BackupPlan | null;
  last_at: number | null;
  last_try: number | null;
  last_error: { code: string; message: string; args?: Record<string, string> } | null;
}

export interface MoveUnfinished {
  path: string;
  kind: 'native' | 'docker' | 'aio';
  php?: string;
}

/** What still names folders of the old NAS after an import. */
export interface MoveLeftovers {
  external: { mount: string; path: string }[];
  settings: { app: string; key: string; accounts: boolean; count: number }[];
}

export interface MoveKey {
  secret_key: string;
  recipient: string;
}

export interface MoveSource {
  id: string;
  host: string;
  user: string;
  created_at: number;
  expires_at: number;
}

export interface MoveCheck {
  key: string;
  state: Severity;
  args?: Args;
}

export interface MoveInspection {
  kind: 'trial' | 'final';
  created_at: number;
  manager_version: string;
  nextcloud_version: string;
  php_version: string;
  database: string;
  database_version: string;
  dsm_version: string;
  architecture: string;
  size: number;
  hostname: string;
  webroot: string;
  data: string;
  project: string;
  backend: string;
  php_profile: string;
  hsts: boolean;
  trusted_domains: string[];
  secrets: string[];
  config_files: string[];
  project_files: string[];
  blocks: string[];
  cron_tasks: string[];
  apps: number;
  program_files: number;
  program_bytes: number;
  program_links: number;
  program_refused: number;
  database_bytes: number;
  data_folders: number;
  data_files: number;
  data_bytes: number;
  data_marker: boolean;
  checks: MoveCheck[];
}

export interface UpdateInfo {
  current: string | null;
  next_major: number | null;
  php_ok: boolean;
  database_ok: boolean;
  blockers: string[];
  services?: ServiceUpdate[];
}

/** A newer image for the database (`database`) or Redis (`cache`). */
export interface ServiceUpdate {
  service: 'database' | 'cache';
  container: string;
  from: string;
  to: string;
  image: string;
  pull_only: boolean;
  major: boolean;
  problem?: string | null;
}

export interface AuditEntry {
  time: number;
  user: string;
  via: string;
  from: string;
  action: string;
  target: string;
  result: string;
}

export interface Device {
  id: string;
  name: string;
  user: string;
  created_at: number;
  last_used: number | null;
  expires_at: number;
  notifications?: boolean;
}

export interface PairingOffer {
  qr: string;
  code: string;
  expires_at: number;
}

export interface DiagnosticReport {
  id: string;
  created_at: number;
  size: number;
  verified: boolean;
  file_name: string;
}

export interface DriftReport {
  checked_at: number;
  dsm_version: string;
  instances: Record<string, Finding[]>;
}

export interface HelperTask {
  task_name: string;
  script: string;
  trusted_sha256: string;
  /** The program carries a valid release signature. */
  signed: boolean;
}
