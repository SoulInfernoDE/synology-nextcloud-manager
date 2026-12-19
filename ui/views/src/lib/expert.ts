// The fields of the expert page. Three places hold a value:
// - `path`: a field of the profile,
// - `system`: a value of Nextcloud's config.php (`expert.system_config`),
// - `ini`: a PHP value (`expert.php_ini`).
// The last two may be empty: then the manager leaves the value alone.

import type { Profile } from '../api/types';
import { at, clearUnset, put } from './target';

type Place =
  | { path: string; system?: never; ini?: never }
  | { system: string; path?: never; ini?: never }
  | { ini: string; path?: never; system?: never };

export type Option = [value: string | number, label?: string];

export type Field = Place & {
  /** Locale key of the name. */
  label: string;
  /** The name in the configuration file. */
  code: string;
  kind: 'text' | 'number' | 'bool' | 'choice' | 'lines';
  options?: Option[];
  min?: number;
  max?: number;
  hint?: string;
  example?: string;
  /** What Nextcloud or the manager uses while the field is empty. */
  standard?: string | number | boolean;
  /** Name in `kept` that keeps the value unset after an adoption. */
  unset?: string;
  when?: (p: Profile) => boolean;
};

export interface Group {
  id: string;
  title: string;
  text?: string;
  /** `kept.leave_…`: while it is on, the manager does not write this part. */
  leave?: string;
  leaveLabel?: string;
  /** Only with a database the manager may write. */
  database?: boolean;
  when?: (p: Profile) => boolean;
  fields: Field[];
}

const native = (p: Profile) => p.runtime?.kind === 'native';
const redis = (p: Profile) => p.cache?.kind !== 'apcu_only';
const ownRedis = (p: Profile) =>
  p.cache?.kind === 'redis_container' || p.cache?.kind === 'redis_package';
const words = (...w: string[]): Option[] => w.map((x) => [x]);
const numbers = Array.from({ length: 16 }, (_, i): Option => [i]);

export const GROUPS: Group[] = [
  {
    id: 'php',
    title: 'settings-php-title',
    when: native,
    fields: [
      {
        path: 'php.memory_limit',
        label: 'settings-php-memory',
        code: 'memory_limit',
        kind: 'text',
        unset: 'php:memory_limit',
      },
      {
        path: 'php.cli_memory_limit',
        label: 'settings-php-cli-memory',
        code: 'memory_limit (occ)',
        kind: 'text',
      },
      {
        path: 'php.upload_max_filesize',
        label: 'settings-php-upload',
        code: 'upload_max_filesize',
        kind: 'text',
        unset: 'php:upload_max_filesize',
      },
      {
        path: 'php.post_max_size',
        label: 'settings-php-post',
        code: 'post_max_size',
        kind: 'text',
        unset: 'php:post_max_size',
      },
      {
        path: 'php.max_execution_time',
        label: 'settings-php-time',
        code: 'max_execution_time',
        kind: 'number',
        min: 30,
        unset: 'php:max_execution_time',
      },
      {
        path: 'php.max_input_time',
        label: 'settings-php-input-time',
        code: 'max_input_time',
        kind: 'number',
        min: -1,
        unset: 'php:max_input_time',
      },
      {
        path: 'php.default_socket_timeout',
        label: 'expert-php-socket-timeout',
        code: 'default_socket_timeout',
        kind: 'number',
        min: 1,
        unset: 'php:default_socket_timeout',
      },
      {
        ini: 'max_input_vars',
        label: 'expert-php-input-vars',
        code: 'max_input_vars',
        kind: 'number',
        min: 1000,
        standard: 1000,
      },
      {
        ini: 'max_file_uploads',
        label: 'expert-php-file-uploads',
        code: 'max_file_uploads',
        kind: 'number',
        min: 1,
        standard: 20,
      },
      {
        path: 'php.timezone',
        label: 'settings-php-timezone',
        code: 'date.timezone',
        kind: 'text',
        example: 'Europe/Berlin',
        unset: 'php:date.timezone',
      },
    ],
  },
  {
    id: 'fpm',
    title: 'expert-group-fpm',
    text: 'expert-group-fpm-text',
    when: native,
    fields: [
      {
        path: 'php.fpm.mode',
        label: 'expert-fpm-mode',
        code: 'pm',
        kind: 'choice',
        options: words('dynamic', 'ondemand', 'static'),
      },
      {
        path: 'php.fpm.max_children',
        label: 'expert-fpm-max',
        code: 'pm.max_children',
        kind: 'number',
        min: 1,
      },
      {
        path: 'php.fpm.start_servers',
        label: 'expert-fpm-start',
        code: 'pm.start_servers',
        kind: 'number',
        min: 1,
        when: (p) => p.php.fpm.mode === 'dynamic',
      },
      {
        path: 'php.fpm.min_spare_servers',
        label: 'expert-fpm-min-spare',
        code: 'pm.min_spare_servers',
        kind: 'number',
        min: 1,
        when: (p) => p.php.fpm.mode === 'dynamic',
      },
      {
        path: 'php.fpm.max_spare_servers',
        label: 'expert-fpm-max-spare',
        code: 'pm.max_spare_servers',
        kind: 'number',
        min: 1,
        when: (p) => p.php.fpm.mode === 'dynamic',
      },
    ],
  },
  {
    id: 'opcache',
    title: 'expert-group-opcache',
    when: native,
    fields: [
      {
        path: 'php.opcache_memory_mb',
        label: 'settings-php-opcache',
        code: 'opcache.memory_consumption',
        kind: 'number',
        min: 64,
        unset: 'php:opcache.memory_consumption',
      },
      {
        path: 'php.opcache_interned_strings_mb',
        label: 'settings-php-interned',
        code: 'opcache.interned_strings_buffer',
        kind: 'number',
        min: 8,
        unset: 'php:opcache.interned_strings_buffer',
      },
      {
        ini: 'opcache.max_accelerated_files',
        label: 'expert-opcache-files',
        code: 'opcache.max_accelerated_files',
        kind: 'number',
        min: 10000,
        standard: 20000,
      },
      {
        ini: 'opcache.revalidate_freq',
        label: 'expert-opcache-revalidate',
        code: 'opcache.revalidate_freq',
        kind: 'number',
        min: 0,
        standard: 60,
      },
      {
        ini: 'opcache.jit_buffer_size',
        label: 'expert-opcache-jit',
        code: 'opcache.jit_buffer_size',
        kind: 'text',
        example: '128M',
      },
      {
        path: 'php.apcu_shm_size',
        label: 'settings-php-apcu',
        code: 'apc.shm_size',
        kind: 'text',
        unset: 'php:apc.shm_size',
      },
    ],
  },
  {
    id: 'database',
    title: 'settings-db-title',
    database: true,
    leave: 'leave_containers',
    leaveLabel: 'expert-leave-containers',
    fields: [
      {
        path: 'database.buffer_pool_size',
        label: 'expert-db-buffer-pool',
        code: 'innodb_buffer_pool_size',
        kind: 'text',
      },
      {
        path: 'database.log_file_size',
        label: 'expert-db-log-file',
        code: 'innodb_log_file_size',
        kind: 'text',
      },
      {
        path: 'database.log_buffer_size',
        label: 'expert-db-log-buffer',
        code: 'innodb_log_buffer_size',
        kind: 'text',
      },
      {
        path: 'database.max_connections',
        label: 'settings-db-connections',
        code: 'max_connections',
        kind: 'number',
        min: 10,
      },
      {
        path: 'database.max_allowed_packet',
        label: 'expert-db-packet',
        code: 'max_allowed_packet',
        kind: 'text',
      },
      {
        path: 'database.tmp_table_size',
        label: 'settings-db-tmp-table',
        code: 'tmp_table_size',
        kind: 'text',
      },
      {
        path: 'database.transaction_isolation',
        label: 'settings-db-isolation',
        code: 'transaction_isolation',
        kind: 'choice',
        options: words('READ-COMMITTED', 'REPEATABLE-READ', 'READ-UNCOMMITTED', 'SERIALIZABLE'),
      },
      {
        path: 'database.slow_log',
        label: 'settings-db-slow-log',
        code: 'slow_query_log',
        kind: 'bool',
      },
      { path: 'database.binlog', label: 'settings-db-binlog', code: 'log_bin', kind: 'bool' },
      {
        path: 'database.binlog_expire_days',
        label: 'settings-db-binlog-days',
        code: 'expire_logs_days',
        kind: 'number',
        min: 0,
        when: (p) => !!p.database.binlog,
      },
    ],
  },
  {
    id: 'redis',
    title: 'settings-redis-title',
    when: redis,
    fields: [
      {
        path: 'cache.maxmemory',
        label: 'settings-redis-maxmemory',
        code: 'maxmemory',
        kind: 'text',
        when: ownRedis,
      },
      {
        path: 'cache.maxmemory_policy',
        label: 'settings-redis-policy',
        code: 'maxmemory-policy',
        kind: 'choice',
        options: words(
          'noeviction',
          'volatile-lru',
          'allkeys-lru',
          'volatile-lfu',
          'allkeys-lfu',
          'volatile-ttl',
        ),
        when: ownRedis,
      },
      {
        path: 'cache.locking',
        label: 'settings-redis-locking',
        code: 'memcache.locking',
        kind: 'bool',
        unset: 'memcache.locking',
      },
      {
        path: 'cache.distributed',
        label: 'settings-redis-distributed',
        code: 'memcache.distributed',
        kind: 'bool',
        unset: 'memcache.distributed',
      },
      {
        path: 'php.sessions_in_redis',
        label: 'settings-redis-sessions',
        code: 'session.save_handler',
        kind: 'bool',
        when: native,
      },
      {
        path: 'cache.dbindex',
        label: 'settings-redis-dbindex',
        code: 'redis.dbindex',
        kind: 'choice',
        options: numbers,
      },
      {
        path: 'cache.session_db',
        label: 'settings-redis-session-db',
        code: 'session.save_path',
        kind: 'choice',
        options: numbers,
        when: (p) => native(p) && !!p.php.sessions_in_redis,
      },
      {
        system: 'filelocking.ttl',
        label: 'expert-nc-lock-ttl',
        code: 'filelocking.ttl',
        kind: 'number',
        min: 60,
        standard: 3600,
      },
    ],
  },
  {
    id: 'nextcloud',
    title: 'expert-group-nextcloud',
    fields: [
      {
        path: 'nextcloud.default_phone_region',
        label: 'settings-nc-region',
        code: 'default_phone_region',
        kind: 'text',
        example: 'DE',
        unset: 'default_phone_region',
      },
      {
        path: 'nextcloud.default_language',
        label: 'expert-nc-language',
        code: 'default_language',
        kind: 'text',
        example: 'de',
        unset: 'default_language',
      },
      {
        path: 'nextcloud.default_locale',
        label: 'expert-nc-locale',
        code: 'default_locale',
        kind: 'text',
        example: 'de_DE',
        unset: 'default_locale',
      },
      {
        system: 'default_timezone',
        label: 'expert-nc-timezone',
        code: 'default_timezone',
        kind: 'text',
        example: 'Europe/Berlin',
        standard: 'UTC',
      },
      {
        system: 'defaultapp',
        label: 'expert-nc-default-app',
        code: 'defaultapp',
        kind: 'text',
        standard: 'dashboard,files',
      },
      {
        system: 'skeletondirectory',
        label: 'expert-nc-skeleton',
        code: 'skeletondirectory',
        kind: 'choice',
        options: [['', 'expert-nc-skeleton-none']],
      },
      {
        path: 'nextcloud.maintenance_window_start',
        label: 'settings-nc-window',
        code: 'maintenance_window_start',
        kind: 'number',
        min: 0,
        max: 23,
        unset: 'maintenance_window_start',
      },
      {
        path: 'nextcloud.overwrite_cli_url',
        label: 'settings-nc-url',
        code: 'overwrite.cli.url',
        kind: 'text',
        example: 'https://cloud.example.com',
        unset: 'overwrite.cli.url',
      },
      {
        path: 'nextcloud.trusted_domains',
        label: 'settings-nc-domains',
        code: 'trusted_domains',
        kind: 'lines',
        hint: 'settings-nc-domains-hint',
      },
      {
        path: 'nextcloud.trusted_proxies',
        label: 'expert-nc-proxies',
        code: 'trusted_proxies',
        kind: 'lines',
        hint: 'expert-nc-proxies-hint',
        unset: 'trusted_proxies',
      },
      {
        system: 'filesystem_check_changes',
        label: 'expert-nc-check-changes',
        code: 'filesystem_check_changes',
        kind: 'choice',
        options: [
          [0, 'expert-nc-check-changes-0'],
          [1, 'expert-nc-check-changes-1'],
        ],
        standard: 0,
      },
      {
        system: 'allow_local_remote_servers',
        label: 'expert-nc-local-servers',
        code: 'allow_local_remote_servers',
        kind: 'bool',
        hint: 'expert-nc-local-servers-hint',
        standard: false,
      },
      {
        system: 'has_internet_connection',
        label: 'expert-nc-internet',
        code: 'has_internet_connection',
        kind: 'bool',
        standard: true,
      },
      {
        system: 'appstoreenabled',
        label: 'expert-nc-appstore',
        code: 'appstoreenabled',
        kind: 'bool',
        standard: true,
      },
      {
        system: 'updatechecker',
        label: 'expert-nc-update-notice',
        code: 'updatechecker',
        kind: 'bool',
        standard: true,
      },
      {
        system: 'upgrade.disable-web',
        label: 'expert-nc-no-web-update',
        code: 'upgrade.disable-web',
        kind: 'bool',
        standard: false,
      },
    ],
  },
  {
    id: 'sessions',
    title: 'expert-group-sessions',
    fields: [
      {
        system: 'session_lifetime',
        label: 'expert-nc-session',
        code: 'session_lifetime',
        kind: 'number',
        min: 300,
        standard: 86400,
      },
      {
        system: 'remember_login_cookie_lifetime',
        label: 'expert-nc-remember',
        code: 'remember_login_cookie_lifetime',
        kind: 'number',
        min: 0,
        standard: 1296000,
      },
      {
        system: 'session_keepalive',
        label: 'expert-nc-keepalive',
        code: 'session_keepalive',
        kind: 'bool',
        standard: true,
      },
      {
        system: 'auto_logout',
        label: 'expert-nc-auto-logout',
        code: 'auto_logout',
        kind: 'bool',
        standard: false,
      },
      {
        system: 'lost_password_link',
        label: 'expert-nc-lost-password',
        code: 'lost_password_link',
        kind: 'text',
        example: 'https://example.com/password',
        hint: 'expert-nc-lost-password-hint',
      },
      {
        system: 'simpleSignUpLink.shown',
        label: 'expert-nc-signup-link',
        code: 'simpleSignUpLink.shown',
        kind: 'bool',
        standard: true,
      },
    ],
  },
  {
    id: 'sharing',
    title: 'expert-group-sharing',
    fields: [
      {
        path: 'nextcloud.sharing.default_quota',
        label: 'label-default-quota',
        code: 'files.default_quota',
        kind: 'text',
        example: '10 GB',
        unset: 'app:files.default_quota',
      },
      {
        path: 'nextcloud.sharing.default_expire_days',
        label: 'expert-nc-share-days',
        code: 'shareapi_expire_after_n_days',
        kind: 'number',
        min: 0,
        hint: 'expert-nc-share-days-hint',
      },
      {
        path: 'nextcloud.sharing.user_enumeration',
        label: 'expert-nc-enumeration',
        code: 'shareapi_allow_share_dialog_user_enumeration',
        kind: 'bool',
        unset: 'app:core.shareapi_allow_share_dialog_user_enumeration',
      },
      {
        path: 'nextcloud.sharing.profile_enabled_by_default',
        label: 'expert-nc-profiles',
        code: 'profile_enabled_by_default',
        kind: 'bool',
        unset: 'app:settings.profile_enabled_by_default',
      },
      {
        path: 'nextcloud.retention.trashbin',
        label: 'expert-nc-trashbin',
        code: 'trashbin_retention_obligation',
        kind: 'text',
        example: 'auto, 30',
        hint: 'expert-nc-retention-hint',
        unset: 'trashbin_retention_obligation',
      },
      {
        path: 'nextcloud.retention.versions',
        label: 'expert-nc-versions',
        code: 'versions_retention_obligation',
        kind: 'text',
        example: 'auto, 30',
        hint: 'expert-nc-retention-hint',
        unset: 'versions_retention_obligation',
      },
      {
        path: 'nextcloud.retention.activity_expire_days',
        label: 'expert-nc-activity',
        code: 'activity_expire_days',
        kind: 'number',
        min: 1,
        unset: 'activity_expire_days',
      },
    ],
  },
  {
    id: 'previews',
    title: 'expert-group-previews',
    fields: [
      {
        system: 'enable_previews',
        label: 'expert-nc-previews',
        code: 'enable_previews',
        kind: 'bool',
        standard: true,
      },
      {
        system: 'preview_max_x',
        label: 'expert-nc-preview-x',
        code: 'preview_max_x',
        kind: 'number',
        min: 256,
        standard: 4096,
      },
      {
        system: 'preview_max_y',
        label: 'expert-nc-preview-y',
        code: 'preview_max_y',
        kind: 'number',
        min: 256,
        standard: 4096,
      },
      {
        system: 'preview_max_memory',
        label: 'expert-nc-preview-memory',
        code: 'preview_max_memory',
        kind: 'number',
        min: -1,
        standard: 256,
      },
      {
        system: 'preview_max_filesize_image',
        label: 'expert-nc-preview-file',
        code: 'preview_max_filesize_image',
        kind: 'number',
        min: -1,
        standard: 50,
      },
      {
        system: 'preview_concurrency_new',
        label: 'expert-nc-preview-new',
        code: 'preview_concurrency_new',
        kind: 'number',
        min: 1,
      },
      {
        system: 'preview_concurrency_all',
        label: 'expert-nc-preview-all',
        code: 'preview_concurrency_all',
        kind: 'number',
        min: 1,
      },
    ],
  },
  {
    id: 'logs',
    title: 'group-logs',
    fields: [
      {
        path: 'nextcloud.loglevel',
        label: 'settings-nc-loglevel',
        code: 'loglevel',
        kind: 'choice',
        options: [0, 1, 2, 3, 4].map((l): Option => [l, `settings-loglevel-${l}`]),
        unset: 'loglevel',
      },
      {
        path: 'nextcloud.log_rotate_size',
        label: 'settings-nc-rotate',
        code: 'log_rotate_size',
        kind: 'number',
        min: 0,
        hint: 'settings-nc-rotate-hint',
        unset: 'log_rotate_size',
      },
      {
        path: 'nextcloud.log_timezone',
        label: 'settings-nc-log-timezone',
        code: 'logtimezone',
        kind: 'text',
        example: 'UTC',
        unset: 'logtimezone',
      },
      {
        path: 'paths.log_file',
        label: 'expert-nc-log-file',
        code: 'logfile',
        kind: 'text',
        hint: 'settings-nc-cache-path-hint',
        unset: 'logfile',
      },
      {
        path: 'paths.temp',
        label: 'settings-nc-temp',
        code: 'tempdirectory',
        kind: 'text',
        hint: 'settings-nc-temp-hint',
        unset: 'tempdirectory',
      },
      {
        path: 'nextcloud.cache_path',
        label: 'settings-nc-cache-path',
        code: 'cache_path',
        kind: 'text',
        hint: 'settings-nc-cache-path-hint',
        unset: 'cache_path',
      },
    ],
  },
  {
    id: 'web',
    title: 'expert-group-web',
    when: native,
    leave: 'leave_web_conf',
    leaveLabel: 'expert-leave-web',
    fields: [
      {
        path: 'web.timeout_seconds',
        label: 'expert-web-timeout',
        code: 'ProxyTimeout',
        kind: 'number',
        min: 60,
      },
      {
        path: 'web.max_request_workers',
        label: 'expert-web-workers',
        code: 'MaxRequestWorkers',
        kind: 'number',
        min: 32,
        when: (p) => p.runtime.web_server === 'apache',
      },
      {
        path: 'web.client_body_timeout',
        label: 'expert-web-body-timeout',
        code: 'client_body_timeout',
        kind: 'number',
        min: 10,
        when: (p) => p.runtime.web_server === 'nginx',
      },
      {
        path: 'web.favicon_redirects',
        label: 'expert-web-favicon',
        code: 'favicon.ico',
        kind: 'bool',
      },
      { path: 'web.hsts', label: 'label-hsts', code: 'Strict-Transport-Security', kind: 'bool' },
    ],
  },
  {
    id: 'jobs',
    title: 'settings-jobs-title',
    leave: 'leave_cron',
    leaveLabel: 'expert-leave-cron',
    fields: [
      {
        path: 'nextcloud.background_mode',
        label: 'expert-jobs-mode',
        code: 'backgroundjobs_mode',
        kind: 'choice',
        options: [
          ['cron', 'settings-jobs-cron'],
          ['webcron', 'settings-jobs-webcron'],
          ['ajax', 'settings-jobs-ajax'],
        ],
        unset: 'app:core.backgroundjobs_mode',
      },
      {
        path: 'cron.interval_minutes',
        label: 'settings-jobs-interval',
        code: 'cron.php',
        kind: 'number',
        min: 1,
        max: 60,
        when: (p) => p.nextcloud.background_mode === 'cron',
      },
      {
        path: 'cron.mail_on_error',
        label: 'expert-jobs-mail',
        code: 'notify_if_error',
        kind: 'bool',
        when: (p) => p.nextcloud.background_mode === 'cron',
      },
    ],
  },
];

export const id = (f: Field): string => f.path ?? f.system ?? f.ini ?? '';

/** Fields that may be left to Nextcloud or the manager. */
export const optional = (f: Field): boolean => !f.path;

/** The value as the input shows it; `null`: nothing is set. */
export function read(p: Profile, f: Field): string | null {
  const v = f.path
    ? at(p, f.path)
    : f.system
      ? p.expert?.system_config?.[f.system]
      : (p.expert?.php_ini?.[f.ini!] ?? (p.kept?.php_ini?.[f.ini!] || null));
  if (v === undefined || v === null) return f.path ? '' : null;
  return Array.isArray(v) ? v.join('\n') : String(v);
}

/** Puts an input's text into the profile; `null` leaves the value alone. */
export function write(p: Profile, f: Field, text: string | null) {
  p.expert ??= {};
  p.kept ??= {};
  if (f.ini) {
    p.expert.php_ini ??= {};
    delete p.kept?.php_ini?.[f.ini];
    if (text === null || text === '') delete p.expert.php_ini[f.ini];
    else p.expert.php_ini[f.ini] = text;
    return;
  }
  const typed = (): unknown => {
    if (f.kind === 'bool') return text === 'true';
    if (f.kind === 'number' || (f.kind === 'choice' && typeof f.options?.[0]?.[0] === 'number'))
      return Number(text);
    if (f.kind === 'lines')
      return (text ?? '')
        .split('\n')
        .map((x) => x.trim())
        .filter(Boolean);
    return (text ?? '').trim();
  };
  if (f.system) {
    p.expert.system_config ??= {};
    // An empty text is a value only where the field offers it.
    if (text === null || (text === '' && f.kind !== 'choice'))
      delete p.expert.system_config[f.system];
    else p.expert.system_config[f.system] = typed();
    clearUnset(p, f.system);
    return;
  }
  if (f.kind === 'number' && (text === '' || !Number.isFinite(Number(text)))) return;
  put(p, f.path!, typed());
  clearUnset(p, f.unset);
  if (f.path === 'nextcloud.sharing.default_expire_days')
    for (const k of ['shareapi_default_expire_date', 'shareapi_expire_after_n_days'])
      clearUnset(p, `app:core.${k}`);
}
