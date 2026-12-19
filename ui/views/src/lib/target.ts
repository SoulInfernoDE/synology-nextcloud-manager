// Helpers for the target state: values by their path in the profile, the
// recommendation of one setting, and the label of each setting.

import type { Profile, SettingState } from '../api/types';
import { t } from '../i18n.svelte';

export const clone = (p: Profile | null | undefined): Profile =>
  JSON.parse(JSON.stringify(p ?? {}));

/** The value at a path such as `php.memory_limit`. */
export const at = (obj: any, path: string): any =>
  path.split('.').reduce<any>((n, k) => n?.[k], obj);

export function put(obj: any, path: string, value: unknown) {
  const parts = path.split('.');
  let node = obj;
  for (const k of parts.slice(0, -1)) node = node[k] ??= {};
  node[parts[parts.length - 1]] = JSON.parse(JSON.stringify(value ?? null));
}

/** A value an adoption kept unset is set from now on. */
export function clearUnset(p: Profile, unsetKey: string | null | undefined) {
  if (!unsetKey || !p.kept) return;
  if (unsetKey.startsWith('php:')) {
    delete p.kept.php_ini?.[unsetKey.slice(4)];
  } else {
    p.kept.nextcloud_unset = (p.kept.nextcloud_unset ?? []).filter((k: string) => k !== unsetKey);
  }
}

/** Takes the recommendation of one setting into the target `p`. */
export function useRecommendation(p: Profile, rec: Profile, key: string, state?: SettingState) {
  clearUnset(p, state?.unset_key);
  if (key === 'kept.nextcloud_unset' && state?.differences?.length) {
    // Only what the card names; a value that is the default stays unset.
    const named = state.differences.map((d) => d.name);
    p.kept.nextcloud_unset = (p.kept.nextcloud_unset ?? []).filter(
      (k: string) => !named.includes(k),
    );
    return;
  }
  if (key === 'cache.kind') {
    for (const k of ['cache.kind', 'cache.project', 'cache.external']) put(p, k, at(rec, k));
    if (p.cache.kind !== 'apcu_only' && !p.php.extensions.includes('redis'))
      p.php.extensions = [...p.php.extensions, 'redis'];
  } else {
    put(p, key, at(rec, key));
  }
  // A part comes with the values the card names, not with those found.
  if (key === 'kept.leave_sysctl') {
    const kernel = (p.kernel ??= { values: {} });
    for (const d of state?.differences ?? []) kernel.values[d.name] = d.wanted;
  }
  if (key === 'kept.leave_cron') put(p, 'cron.mail_on_error', at(rec, 'cron.mail_on_error'));
}

/** Settings whose value is a list, and how the list is written. */
const LISTS: Record<string, string> = {
  'kept.open_basedir': ':',
  'nextcloud.trusted_domains': '\n',
};

/**
 * For a list setting, what the recommendation adds and takes away; `null`
 * for other settings.
 */
export function listChange(
  key: string,
  current: string | null | undefined,
  recommended: string | null | undefined,
): { added: string[]; removed: string[] } | null {
  const sep = LISTS[key];
  if (!sep) return null;
  const parts = (v: string | null | undefined) =>
    (v ?? '')
      .split(sep)
      .map((x) => x.trim().replace(/\/+$/, ''))
      .filter((x) => x);
  const now = parts(current);
  const rec = parts(recommended);
  return {
    added: rec.filter((x) => !now.includes(x)),
    removed: now.filter((x) => !rec.includes(x)),
  };
}

/** A stored value as people read it; `key` names the setting. */
export function shown(v: string | null | undefined, key = ''): string {
  if (key.startsWith('kept.leave_') && (v === 'true' || v === 'false'))
    return t(v === 'true' ? 'value-as-found' : 'value-managed');
  if (key.startsWith('kept.') && v === '') return t('value-managed');
  if (v === null || v === undefined) return t('unknown');
  if (v === 'true') return t('yes');
  if (v === 'false') return t('no');
  if (v === 'none') return t('settings-redis-none');
  if (v === '') return t('settings-empty');
  return v.replace(/\n/g, ', ');
}

const LABELS: Record<string, string> = {
  'php.memory_limit': 'settings-php-memory',
  'php.upload_max_filesize': 'settings-php-upload',
  'php.post_max_size': 'settings-php-post',
  'php.max_execution_time': 'settings-php-time',
  'php.max_input_time': 'settings-php-input-time',
  'php.apcu_shm_size': 'settings-php-apcu',
  'php.opcache_memory_mb': 'settings-php-opcache',
  'php.opcache_interned_strings_mb': 'settings-php-interned',
  'php.timezone': 'settings-php-timezone',
  'php.cli_memory_limit': 'settings-php-cli-memory',
  'nextcloud.default_phone_region': 'settings-nc-region',
  'nextcloud.maintenance_window_start': 'settings-nc-window',
  'nextcloud.loglevel': 'settings-nc-loglevel',
  'nextcloud.log_rotate_size': 'settings-nc-rotate',
  'nextcloud.log_timezone': 'settings-nc-log-timezone',
  'paths.temp': 'settings-nc-temp',
  'nextcloud.cache_path': 'settings-nc-cache-path',
  'nextcloud.overwrite_cli_url': 'settings-nc-url',
  'nextcloud.trusted_domains': 'settings-nc-domains',
  'nextcloud.background_mode': 'settings-jobs-title',
  'cron.interval_minutes': 'settings-jobs-interval',
  'cache.kind': 'settings-redis-source',
  'cache.locking': 'settings-redis-locking',
  'cache.distributed': 'settings-redis-distributed',
  'cache.local_in_redis': 'settings-redis-local',
  'php.sessions_in_redis': 'settings-redis-sessions',
  'cache.maxmemory': 'settings-redis-maxmemory',
  'cache.maxmemory_policy': 'settings-redis-policy',
  'cache.dbindex': 'settings-redis-dbindex',
  'database.buffer_pool_size': 'settings-db-buffer-pool',
  'database.max_connections': 'settings-db-connections',
  'database.max_allowed_packet': 'settings-db-packet',
  'database.transaction_isolation': 'settings-db-isolation',
  'database.tmp_table_size': 'settings-db-tmp-table',
  'database.binlog': 'settings-db-binlog',
  'database.binlog_expire_days': 'settings-db-binlog-days',
  'database.slow_log': 'settings-db-slow-log',
  'php.output_buffering': 'label-output-buffering',
  'kept.open_basedir': 'label-open-basedir',
  'kept.php_ini': 'label-kept-php-ini',
  'kept.nextcloud_unset': 'label-kept-nextcloud',
  'kept.leave_php_cli': 'label-leave-php-cli',
  'kept.leave_web_conf': 'label-leave-web-conf',
  'kept.leave_sysctl': 'label-leave-sysctl',
  'kept.leave_cron': 'label-leave-cron',
  'web.hsts': 'label-hsts',
};

/** The name of a setting as the settings page shows it. */
export const label = (key: string): string => (LABELS[key] ? t(LABELS[key]) : key);
