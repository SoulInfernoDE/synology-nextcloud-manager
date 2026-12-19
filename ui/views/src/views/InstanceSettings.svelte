<script lang="ts">
  import type {
    Profile,
    RedisSources,
    SettingsArea,
    SettingsReport,
    ValidationIssue,
  } from '../api/types';
  import PlanDialog from '../components/PlanDialog.svelte';
  import {
    at,
    clearUnset,
    clone,
    shown,
    useRecommendation as applyRecommendation,
    put,
  } from '../lib/target';
  import { t } from '../i18n.svelte';
  import { useState } from '../state.svelte';
  import { untrack } from 'svelte';

  // The target state of one installation: for every setting what it has
  // now, what the user wants and what the manager recommends. Saving the
  // target changes nothing; applying runs the usual plan with preview,
  // backup, password and undo.

  const s = useState();
  let original = $state<Profile>(clone(s.detail?.profile));
  let p = $state<Profile>(clone(s.detail?.profile));
  let sources = $state<RedisSources | null>(null);
  let issues = $state<ValidationIssue[]>([]);
  let error = $state<string | null>(null);
  let externalPassword = $state('');
  let message = $state<string | null>(null);
  let report = $state<SettingsReport | null>(null);
  const byKey = $derived(Object.fromEntries((report?.settings ?? []).map((x) => [x.key, x])));
  const zones = $derived(
    [
      ...new Set([...(s.info?.system.timezone_group ?? []), s.info?.system.timezone ?? '', 'UTC']),
    ].filter(Boolean),
  );
  let plan = $state<{ profile: Profile; areas: SettingsArea[] } | null>(null);
  let domains = $state(
    ((s.detail?.profile?.nextcloud?.trusted_domains as string[]) ?? []).join('\n'),
  );

  const native = $derived(p.runtime?.kind === 'native');
  const redisOn = $derived(p.cache?.kind !== 'apcu_only');
  const projectManaged = $derived(Boolean(s.detail?.project_managed));
  const pkg = $derived(sources?.candidates.find((c) => c.kind === 'package') ?? null);
  // The container behind the address this installation uses now.
  const ownRedis = $derived(
    sources?.candidates.find(
      (c) => c.kind === 'container' && c.used_by.includes(s.current?.name ?? ''),
    ) ?? null,
  );
  const dbType = $derived(
    String(
      (s.detail?.observed?.system_config as Record<string, unknown> | undefined)?.['dbtype'] ?? '',
    ),
  );

  // Another installation chosen: start again from its profile.
  let shownId = $state(s.detail?.summary.id ?? '');
  $effect(() => {
    const id = s.detail?.summary.id ?? '';
    if (id !== untrack(() => shownId)) {
      shownId = id;
      untrack(reset);
    }
    untrack(loadReport);
  });

  async function loadSources() {
    try {
      sources = await s.api.redis();
    } catch {
      sources = { candidates: [], package_installed: false, package_source: null };
    }
  }
  $effect(() => {
    untrack(loadSources);
  });

  let sourceBusy = $state(false);
  let sourceError = $state<string | null>(null);
  async function withSources(work: () => Promise<unknown>) {
    sourceBusy = true;
    sourceError = null;
    try {
      await work();
      await loadSources();
    } catch (e) {
      sourceError = s.message(e);
    } finally {
      sourceBusy = false;
    }
  }
  async function addSource() {
    if (!(await s.ensureStepUp())) return;
    await withSources(() => s.api.addSynoCommunity());
  }

  function reset() {
    original = clone(s.detail?.profile);
    p = clone(s.detail?.profile);
    domains = ((p.nextcloud?.trusted_domains as string[]) ?? []).join('\n');
    externalPassword = '';
    issues = [];
    error = null;
  }

  function chooseSource(kind: string) {
    p.cache.kind = kind;
    if (kind === 'apcu_only') {
      p.php.sessions_in_redis = false;
    } else if (!p.php.extensions.includes('redis')) {
      p.php.extensions = [...p.php.extensions, 'redis'];
    }
    if (kind === 'redis_container' && !p.cache.project && !projectManaged && native) {
      const name = String(s.current?.name ?? 'nextcloud').replace(/[^A-Za-z0-9_-]/g, '-');
      p.cache.project = `/volume1/docker/${name}-redis`;
    }
    if (kind !== 'redis_container') p.cache.project = original.cache?.project ?? '';
  }

  // The target: saving it changes nothing on the NAS; "apply" plans the
  // settings whose target the installation does not have yet.
  async function save(andApply: boolean) {
    error = null;
    message = null;
    const next = clone(p);
    for (const x of report?.settings ?? [])
      if (x.unset_key && JSON.stringify(at(next, x.key)) !== JSON.stringify(at(original, x.key)))
        clearUnset(next, x.unset_key);
    next.nextcloud.trusted_domains = domains
      .split('\n')
      .map((d) => d.trim())
      .filter(Boolean);
    next.nextcloud.log_rotate_size = Number(next.nextcloud.log_rotate_size) || 0;
    try {
      if (
        next.cache.kind === 'redis_external' &&
        next.cache.external.password &&
        externalPassword
      ) {
        if (!(await s.ensureStepUp())) return;
        await s.api.redisPassword(externalPassword);
        externalPassword = '';
      }
      const v = await s.api.saveProfile(s.selected!, next);
      issues = v.issues;
      if (!v.ok) return;
      await s.loadDetail();
      reset();
      const r = await loadReport();
      if (!r) return;
      if (andApply && r.not_applied > 0) {
        const areas = [
          ...new Set(
            r.settings
              .filter(
                (x) =>
                  !x.applied && (r.database_managed || r.database_own || x.area !== 'database'),
              )
              .map((x) => x.area),
          ),
        ];
        plan = { profile: clone(s.detail?.profile), areas };
      } else {
        message = r.not_applied
          ? t('settings-saved-pending', { count: r.not_applied })
          : t('settings-saved');
      }
    } catch (e) {
      error = s.message(e);
    }
  }

  async function loadReport(): Promise<SettingsReport | null> {
    if (!s.selected) return null;
    try {
      report = await s.api.settingsReport(s.selected);
    } catch {
      report = null;
    }
    return report;
  }

  // Back to the manager's recommendation, for one setting or a group.
  function useRecommendation(key: string) {
    const rec = report?.recommended;
    if (!rec) return;
    applyRecommendation(p, rec, key, byKey[key]);
    if (key === 'nextcloud.trusted_domains')
      domains = ((at(rec, key) as string[]) ?? []).join('\n');
  }
  // The target back to what the installation has now, for one setting or
  // all that are not applied: for an old target the installation never had.
  function useCurrent(key: string) {
    const x = byKey[key];
    if (!x || x.current === null || x.current === undefined || key.startsWith('kept.')) return;
    const old = at(p, key);
    if (key === 'nextcloud.trusted_domains') {
      domains = x.current;
      return;
    }
    if (typeof old === 'number') {
      const n = Number(x.current);
      if (Number.isFinite(n)) put(p, key, n);
    } else if (typeof old === 'boolean') {
      put(p, key, x.current === 'true');
    } else if (typeof old === 'string') {
      put(p, key, x.current);
    }
  }
  function useCurrentAll() {
    for (const x of report?.settings ?? []) if (!x.applied) useCurrent(x.key);
  }
  const pendingCount = $derived(
    (report?.settings ?? []).filter((x) => !x.applied && !x.key.startsWith('kept.')).length,
  );

  function useRecommendations(area: SettingsArea) {
    for (const x of report?.settings ?? [])
      if (x.area === area && x.own_choice) useRecommendation(x.key);
  }

  async function closed() {
    plan = null;
    await s.loadDetail();
    reset();
    await loadReport();
  }

  const policies = [
    'noeviction',
    'volatile-lru',
    'allkeys-lru',
    'volatile-lfu',
    'allkeys-lfu',
    'volatile-ttl',
  ];
  const databases = Array.from({ length: 16 }, (_, i) => i);
  const isolations = ['READ-COMMITTED', 'REPEATABLE-READ', 'READ-UNCOMMITTED', 'SERIALIZABLE'];
  let copied = $state(false);
  async function copySnippet() {
    try {
      await navigator.clipboard.writeText(report?.database_snippet ?? '');
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      copied = false;
    }
  }
</script>

<div class="stack">
  <div class="row spread">
    <h1>{t('settings-page-title')}</h1>
    {#if report?.settings.some((x) => x.own_choice && !x.in_place && !x.kept)}
      <button class="btn" onclick={() => (s.page = 'overview')}>{t('improve-open')}</button>
    {/if}
  </div>
  <p class="muted">{t('settings-page-text')}</p>
  {#if pendingCount > 0}
    <div class="notice warn row spread">
      <span>{t('settings-not-applied', { count: pendingCount })}</span>
      <button class="btn small" onclick={useCurrentAll}>{t('settings-use-current-all')}</button>
    </div>
  {/if}

  {#if !s.current?.adopted || !s.detail?.profile}
    <p class="notice">{t('expert-not-adopted')}</p>
  {:else}
    <!-- Redis -->
    <section class="card stack" aria-labelledby="redis-h">
      <div class="row spread">
        <h2 id="redis-h">{t('settings-redis-title')}</h2>
        {#if report?.settings.some((x) => x.area === 'redis' && x.own_choice)}
          <button class="btn ghost small" onclick={() => useRecommendations('redis')}
            >{t('settings-use-recommendations')}</button
          >
        {/if}
      </div>
      <p class="muted">{t('settings-redis-text')}</p>
      <fieldset class="stack">
        <legend>{t('settings-redis-source')}</legend>
        <label class="choice"
          ><input
            type="radio"
            name="redis-source"
            checked={p.cache.kind === 'apcu_only'}
            onchange={() => chooseSource('apcu_only')}
          /><span
            ><strong>{t('settings-redis-none')}</strong><span class="muted small"
              >{t('settings-redis-none-text')}</span
            ></span
          ></label
        >
        <label class="choice"
          ><input
            type="radio"
            name="redis-source"
            checked={p.cache.kind === 'redis_container'}
            onchange={() => chooseSource('redis_container')}
          /><span
            ><strong>{t('settings-redis-container')}</strong><span class="muted small"
              >{t('settings-redis-container-text')}</span
            ></span
          ></label
        >
        {#if native}
          <label class="choice" class:disabled={!sources?.package_installed}
            ><input
              type="radio"
              name="redis-source"
              disabled={!sources?.package_installed}
              checked={p.cache.kind === 'redis_package'}
              onchange={() => chooseSource('redis_package')}
            /><span
              ><strong>{t('settings-redis-package')}</strong><span class="muted small"
                >{sources === null
                  ? t('loading')
                  : sources.package_installed
                    ? t('settings-redis-package-text')
                    : t('settings-redis-package-missing')}</span
              ></span
            ></label
          >
          {#if sources && !sources.package_installed}
            <div class="notice stack small" aria-live="polite">
              <p>
                {sources.package_source === false
                  ? t('settings-source-missing')
                  : sources.package_source
                    ? t('settings-source-added')
                    : t('settings-source-unknown')}
              </p>
              {#if sourceError}<p class="notice bad" role="alert">{sourceError}</p>{/if}
              <div class="row">
                {#if sources.package_source === false}
                  <button
                    type="button"
                    class="btn small primary"
                    disabled={sourceBusy}
                    onclick={addSource}
                    >{sourceBusy ? t('working') : t('settings-source-add')}</button
                  >
                {/if}
                <button
                  type="button"
                  class="btn small"
                  disabled={sourceBusy}
                  onclick={() => withSources(async () => {})}>{t('settings-source-recheck')}</button
                >
              </div>
            </div>
          {/if}
        {/if}
        <label class="choice"
          ><input
            type="radio"
            name="redis-source"
            checked={p.cache.kind === 'redis_external'}
            onchange={() => chooseSource('redis_external')}
          /><span
            ><strong>{t('settings-redis-external')}</strong>{#if ownRedis}<span class="small"
                >{t('settings-redis-own-container', {
                  name: ownRedis.name,
                  project: ownRedis.project || ownRedis.name,
                })}</span
              >{/if}<span class="muted small">{t('settings-redis-external-text')}</span></span
          ></label
        >
      </fieldset>
      {@render meta('cache.kind')}

      {#if p.cache.kind === 'redis_container' && native && !projectManaged}
        <label class="field"
          >{t('settings-redis-project')}<input type="text" bind:value={p.cache.project} /><span
            class="hint">{t('settings-redis-project-hint')}</span
          ></label
        >
      {/if}
      {#if p.cache.kind === 'redis_package' && pkg && pkg.notes.length}
        <div class="notice warn">
          <strong>{t('settings-redis-package-notes')}</strong>
          <ul>
            {#each pkg.notes as n, k (k)}<li>{t(n)}</li>{/each}
          </ul>
          <p class="small">{t('settings-redis-package-fix')}</p>
        </div>
      {/if}
      {#if p.cache.kind === 'redis_external'}
        <div class="grid-2">
          <label class="field"
            >{t('settings-redis-host')}<input
              type="text"
              bind:value={p.cache.external.host}
              placeholder="cache.example.com"
            /></label
          >
          <label class="field"
            >{t('settings-redis-port')}<input
              type="number"
              min="1"
              max="65535"
              bind:value={p.cache.external.port}
            /></label
          >
          <label class="field"
            >{t('settings-redis-socket')}<input
              type="text"
              bind:value={p.cache.external.socket}
            /><span class="hint">{t('settings-redis-socket-hint')}</span></label
          >
        </div>
        <label class="check"
          ><input type="checkbox" bind:checked={p.cache.external.password} />
          {t('settings-redis-uses-password')}</label
        >
        {#if p.cache.external.password}
          <label class="field"
            >{t('settings-redis-password')}<input
              type="password"
              autocomplete="new-password"
              bind:value={externalPassword}
            /><span class="hint">{t('settings-redis-password-hint')}</span></label
          >
        {/if}
      {/if}

      {#if redisOn}
        <fieldset class="stack">
          <legend>{t('settings-redis-roles')}</legend>
          <label class="check"
            ><input type="checkbox" bind:checked={p.cache.locking} />
            <span
              ><strong>{t('settings-redis-locking')}</strong>
              <span class="muted small">{t('settings-redis-locking-text')}</span>{@render meta(
                'cache.locking',
              )}</span
            ></label
          >
          <label class="check"
            ><input type="checkbox" bind:checked={p.cache.distributed} />
            <span
              ><strong>{t('settings-redis-distributed')}</strong>
              <span class="muted small">{t('settings-redis-distributed-text')}</span>{@render meta(
                'cache.distributed',
              )}</span
            ></label
          >
          {#if native}
            <label class="check"
              ><input type="checkbox" bind:checked={p.php.sessions_in_redis} />
              <span
                ><strong>{t('settings-redis-sessions')}</strong>
                <span class="muted small">{t('settings-redis-sessions-text')}</span>{@render meta(
                  'php.sessions_in_redis',
                )}</span
              ></label
            >
          {/if}
          <label class="check"
            ><input type="checkbox" bind:checked={p.cache.local_in_redis} />
            <span
              ><strong>{t('settings-redis-local')}</strong>
              <span class="muted small">{t('settings-redis-local-text')}</span>{@render meta(
                'cache.local_in_redis',
              )}</span
            ></label
          >
        </fieldset>
        <div class="grid-2">
          <label class="field"
            >{t('settings-redis-dbindex')}<select bind:value={p.cache.dbindex}>
              {#each databases as d (d)}<option value={d}>{d}</option>{/each}
            </select><span class="hint">{t('settings-redis-dbindex-hint')}</span>{@render meta(
              'cache.dbindex',
            )}</label
          >
          {#if p.php.sessions_in_redis && native}
            <label class="field"
              >{t('settings-redis-session-db')}<select bind:value={p.cache.session_db}>
                {#each databases as d (d)}<option value={d}>{d}</option>{/each}
              </select></label
            >
          {/if}
          {#if p.cache.kind === 'redis_container' || p.cache.kind === 'redis_package'}
            <label class="field"
              >{t('settings-redis-maxmemory')}<input
                type="text"
                bind:value={p.cache.maxmemory}
              /><span class="hint">{t('settings-redis-maxmemory-hint')}</span></label
            >
            <label class="field"
              >{t('settings-redis-policy')}<select bind:value={p.cache.maxmemory_policy}>
                {#each policies as x (x)}<option value={x}>{x}</option>{/each}
              </select></label
            >
          {/if}
        </div>
      {/if}
      <p class="notice small">{t('settings-redis-no-database')}</p>

      {#if sources && sources.candidates.length}
        <details>
          <summary>{t('settings-redis-found')}</summary>
          <ul class="found">
            {#each sources.candidates as c, n (n)}
              <li>
                <strong>{c.name}</strong>
                <span class="badge {c.usable ? 'ok' : 'warning'}"
                  >{c.kind === 'container' && c.used_by.length
                    ? t('redis-kind-own-container')
                    : t(`redis-kind-${c.kind}`)}</span
                >
                {#if c.version}<span class="muted small">{c.version}</span>{/if}
                {#if c.used_by.length}<div class="small">
                    {t('redis-used-by', { names: c.used_by.join(', ') })}
                  </div>{/if}
                {#each c.notes as n, k (k)}<div class="muted small">{t(n)}</div>{/each}
              </li>
            {/each}
          </ul>
        </details>
      {/if}
    </section>

    <!-- PHP -->
    {#if native}
      <section class="card stack" aria-labelledby="php-h">
        <div class="row spread">
          <h2 id="php-h">{t('settings-php-title')}</h2>
          {#if report?.settings.some((x) => x.area === 'php' && x.own_choice)}
            <button class="btn ghost small" onclick={() => useRecommendations('php')}
              >{t('settings-use-recommendations')}</button
            >
          {/if}
        </div>
        <div class="grid-2">
          <label class="field"
            >{t('settings-php-memory')}<input
              type="text"
              bind:value={p.php.memory_limit}
            />{@render meta('php.memory_limit')}</label
          >
          <label class="field"
            >{t('settings-php-upload')}<input
              type="text"
              bind:value={p.php.upload_max_filesize}
            /><span class="hint">{t('settings-php-upload-hint')}</span>{@render meta(
              'php.upload_max_filesize',
            )}</label
          >
          <label class="field"
            >{t('settings-php-post')}<input
              type="text"
              bind:value={p.php.post_max_size}
            />{@render meta('php.post_max_size')}</label
          >
          <label class="field"
            >{t('settings-php-time')}<input
              type="number"
              min="30"
              bind:value={p.php.max_execution_time}
            />{@render meta('php.max_execution_time')}</label
          >
          <label class="field"
            >{t('settings-php-input-time')}<input
              type="number"
              min="-1"
              bind:value={p.php.max_input_time}
            />{@render meta('php.max_input_time')}</label
          >
          <label class="field"
            >{t('settings-php-apcu')}<input
              bind:value={p.php.apcu_shm_size}
              placeholder="128M"
            />{@render meta('php.apcu_shm_size')}</label
          >
          <label class="field"
            >{t('settings-php-opcache')}<input
              type="number"
              min="64"
              bind:value={p.php.opcache_memory_mb}
            />{@render meta('php.opcache_memory_mb')}</label
          >
          <label class="field"
            >{t('settings-php-interned')}<input
              type="number"
              min="8"
              bind:value={p.php.opcache_interned_strings_mb}
            />{@render meta('php.opcache_interned_strings_mb')}</label
          >
          <label class="field"
            >{t('settings-php-timezone')}<input
              type="text"
              bind:value={p.php.timezone}
              list="ncm-zones"
              placeholder="Europe/Berlin"
            /><span class="hint"
              >{t('settings-php-timezone-hint', {
                label: s.info?.system.timezone_label || s.info?.system.timezone || '',
              })}</span
            >{@render meta('php.timezone')}</label
          >
          <label class="field"
            >{t('settings-php-cli-memory')}<input
              type="text"
              bind:value={p.php.cli_memory_limit}
            />{@render meta('php.cli_memory_limit')}</label
          >
        </div>
      </section>
    {/if}

    <!-- Nextcloud -->
    <section class="card stack" aria-labelledby="nc-h">
      <div class="row spread">
        <h2 id="nc-h">{t('settings-nc-title')}</h2>
        {#if report?.settings.some((x) => x.area === 'nextcloud' && x.own_choice)}
          <button class="btn ghost small" onclick={() => useRecommendations('nextcloud')}
            >{t('settings-use-recommendations')}</button
          >
        {/if}
      </div>
      <div class="grid-2">
        <label class="field"
          >{t('settings-nc-region')}<input
            type="text"
            maxlength="2"
            bind:value={p.nextcloud.default_phone_region}
            placeholder="DE"
          /><span class="hint">{t('settings-nc-region-hint')}</span>{@render meta(
            'nextcloud.default_phone_region',
          )}</label
        >
        <label class="field"
          >{t('settings-nc-window')}<input
            type="number"
            min="0"
            max="23"
            bind:value={p.nextcloud.maintenance_window_start}
          /><span class="hint">{t('settings-nc-window-hint')}</span>{@render meta(
            'nextcloud.maintenance_window_start',
          )}</label
        >
        <label class="field"
          >{t('settings-nc-loglevel')}<select bind:value={p.nextcloud.loglevel}>
            {#each [0, 1, 2, 3, 4] as l (l)}<option value={l}>{t(`settings-loglevel-${l}`)}</option
              >{/each}
          </select>{@render meta('nextcloud.loglevel')}</label
        >
        <label class="field"
          >{t('settings-nc-rotate')}<input
            type="number"
            min="0"
            bind:value={p.nextcloud.log_rotate_size}
          /><span class="hint">{t('settings-nc-rotate-hint')}</span>{@render meta(
            'nextcloud.log_rotate_size',
          )}</label
        >
        <label class="field"
          >{t('settings-nc-log-timezone')}<input
            type="text"
            list="ncm-zones"
            bind:value={p.nextcloud.log_timezone}
            placeholder="UTC"
          /><span class="hint">{t('settings-nc-log-timezone-hint')}</span>{@render meta(
            'nextcloud.log_timezone',
          )}</label
        >
        <label class="field"
          >{t('settings-nc-temp')}<input type="text" bind:value={p.paths.temp} /><span class="hint"
            >{t('settings-nc-temp-hint')}</span
          >{@render meta('paths.temp')}</label
        >
        <label class="field"
          >{t('settings-nc-cache-path')}<input
            type="text"
            bind:value={p.nextcloud.cache_path}
          /><span class="hint">{t('settings-nc-cache-path-hint')}</span>{@render meta(
            'nextcloud.cache_path',
          )}</label
        >
        <label class="field"
          >{t('settings-nc-url')}<input
            type="text"
            bind:value={p.nextcloud.overwrite_cli_url}
            placeholder="https://cloud.example.com"
          /><span class="hint">{t('settings-nc-url-hint')}</span>{@render meta(
            'nextcloud.overwrite_cli_url',
          )}</label
        >
        <label class="field"
          >{t('settings-nc-domains')}<textarea rows="3" bind:value={domains}></textarea><span
            class="hint">{t('settings-nc-domains-hint')}</span
          >{@render meta('nextcloud.trusted_domains')}</label
        >
      </div>
    </section>

    <!-- Background jobs -->
    <section class="card stack" aria-labelledby="jobs-h">
      <div class="row spread">
        <h2 id="jobs-h">{t('settings-jobs-title')}</h2>
        {#if report?.settings.some((x) => x.area === 'background_jobs' && x.own_choice)}
          <button class="btn ghost small" onclick={() => useRecommendations('background_jobs')}
            >{t('settings-use-recommendations')}</button
          >
        {/if}
      </div>
      <fieldset class="stack">
        <legend class="visually-hidden">{t('settings-jobs-title')}</legend>
        {#each ['cron', 'webcron', 'ajax'] as mode (mode)}
          <label class="choice"
            ><input
              type="radio"
              name="jobs"
              value={mode}
              bind:group={p.nextcloud.background_mode}
            /><span
              ><strong>{t(`settings-jobs-${mode}`)}</strong><span class="muted small"
                >{t(`settings-jobs-${mode}-text`)}</span
              ></span
            ></label
          >
        {/each}
      </fieldset>
      {@render meta('nextcloud.background_mode')}
      {#if p.nextcloud.background_mode === 'cron'}
        <label class="field narrow"
          >{t('settings-jobs-interval')}<input
            type="number"
            min="1"
            max="60"
            bind:value={p.cron.interval_minutes}
          />{@render meta('cron.interval_minutes')}</label
        >
      {/if}
    </section>

    <!-- Database -->
    <section class="card stack" aria-labelledby="db-h">
      <div class="row spread">
        <h2 id="db-h">{t('settings-db-title')}</h2>
        {#if report?.settings.some((x) => x.area === 'database' && x.own_choice)}
          <button class="btn ghost small" onclick={() => useRecommendations('database')}
            >{t('settings-use-recommendations')}</button
          >
        {/if}
      </div>
      <p>
        {t('settings-db-type')}: <strong>{dbType || t('unknown')}</strong>
      </p>
      {#if report?.settings.some((x) => x.area === 'database')}
        {#if !report.database_managed}
          <p class="notice small">
            {report.database_own
              ? t('settings-db-own-ask', { name: report.database_own })
              : t('settings-db-own')}
          </p>
        {/if}
        <div class="grid-2">
          <label class="field"
            >{t('settings-db-buffer-pool')}<input
              type="text"
              bind:value={p.database.buffer_pool_size}
            /><span class="hint">{t('settings-db-buffer-pool-hint')}</span>{@render meta(
              'database.buffer_pool_size',
            )}</label
          >
          <label class="field"
            >{t('settings-db-connections')}<input
              type="number"
              min="10"
              bind:value={p.database.max_connections}
            />{@render meta('database.max_connections')}</label
          >
          <label class="field"
            >{t('settings-db-packet')}<input
              type="text"
              bind:value={p.database.max_allowed_packet}
            />{@render meta('database.max_allowed_packet')}</label
          >
          <label class="field"
            >{t('settings-db-tmp-table')}<input
              type="text"
              bind:value={p.database.tmp_table_size}
            />{@render meta('database.tmp_table_size')}</label
          >
          <label class="field"
            >{t('settings-db-isolation')}<select bind:value={p.database.transaction_isolation}>
              {#each isolations as x (x)}<option value={x}>{x}</option>{/each}
            </select><span class="hint">{t('settings-db-isolation-hint')}</span>{@render meta(
              'database.transaction_isolation',
            )}</label
          >
        </div>
        <label class="check"
          ><input type="checkbox" bind:checked={p.database.binlog} />
          <span
            ><strong>{t('settings-db-binlog')}</strong>
            <span class="muted small">{t('settings-db-binlog-text')}</span>{@render meta(
              'database.binlog',
            )}</span
          ></label
        >
        {#if p.database.binlog}
          <label class="field"
            >{t('settings-db-binlog-days')}<input
              type="number"
              min="1"
              bind:value={p.database.binlog_expire_days}
            />{@render meta('database.binlog_expire_days')}</label
          >
        {/if}
        <label class="check"
          ><input type="checkbox" bind:checked={p.database.slow_log} />
          <span
            ><strong>{t('settings-db-slow-log')}</strong>
            <span class="muted small">{t('settings-db-slow-log-text')}</span>{@render meta(
              'database.slow_log',
            )}</span
          ></label
        >
        {#if !report.database_managed && report.database_snippet}
          <details>
            <summary>{t('settings-db-snippet')}</summary>
            <p class="muted small">{t('settings-db-snippet-text')}</p>
            <pre class="snippet">{report.database_snippet}</pre>
            <button type="button" class="btn small" onclick={copySnippet}
              >{copied ? t('settings-db-copied') : t('settings-db-copy')}</button
            >
          </details>
        {/if}
      {/if}
      <p class="muted small">{t('settings-db-note')}</p>
    </section>

    {#if issues.length}
      <div class="notice warn" role="alert">
        <strong>{t('expert-issues')}</strong>
        <ul>
          {#each issues as i, n (n)}<li>
              <span class="badge {i.severity}">{t(`severity-${i.severity}`)}</span>
              {t(i.message, i.args)}
            </li>{/each}
        </ul>
      </div>
    {/if}
    {#if message}<p class="notice good" role="status">{message}</p>{/if}
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    <datalist id="ncm-zones">
      {#each zones as z (z)}<option value={z}></option>{/each}
    </datalist>
    <div class="row">
      <button class="btn primary" onclick={() => save(true)}>{t('settings-save-apply')}</button>
      <button class="btn" onclick={() => save(false)}>{t('settings-save')}</button>
      <button class="btn" onclick={reset}>{t('settings-reset')}</button>
    </div>
  {/if}
</div>

{#snippet meta(key: string)}
  {@const x = byKey[key]}
  {#if x}
    <span class="meta small">
      <span class="muted">{t('settings-now')}: <code>{shown(x.current, key)}</code></span>
      {#if !x.applied}<span class="badge warning">{t('settings-pending')}</span>
        {#if x.current !== null && x.current !== undefined && !key.startsWith('kept.')}
          <button
            type="button"
            class="btn ghost small"
            onclick={(e) => {
              e.preventDefault();
              useCurrent(key);
            }}>{t('settings-use-current')}</button
          >
        {/if}
      {/if}
      {#if x.own_choice}
        <span class="badge info">{t('settings-own-choice')}</span>
        <span class="muted"
          >{t('settings-recommended')}: <code>{shown(x.recommended, key)}</code></span
        >
        <button
          type="button"
          class="btn ghost small"
          onclick={(e) => {
            e.preventDefault();
            useRecommendation(key);
          }}>{t('settings-use-recommendation')}</button
        >
      {/if}
      {#if x.recommendation_changed}<span class="badge info"
          >{t('settings-recommendation-changed')}</span
        >{/if}
    </span>
  {/if}
{/snippet}

{#if plan}
  <PlanDialog findings={[]} profile={plan.profile} areas={plan.areas} onclose={closed} />
{/if}

<style>
  .grid-2 {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 12px;
  }
  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
  }
  legend {
    font-weight: 650;
    margin-bottom: 6px;
  }
  .choice {
    display: grid;
    grid-template-columns: 22px 1fr;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--ncm-border);
    border-radius: var(--ncm-radius-s);
    cursor: pointer;
  }
  .choice > span,
  .check > span {
    display: flex;
    flex-direction: column;
  }
  .choice:has(input:checked) {
    border-color: var(--ncm-accent);
    background: var(--ncm-accent-soft);
  }
  .choice.disabled {
    opacity: 0.6;
    cursor: not-allowed;
  }
  .check {
    display: grid;
    grid-template-columns: 22px 1fr;
    gap: 10px;
    align-items: start;
  }
  .found {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    align-items: center;
    font-weight: 400;
  }
  .narrow {
    max-width: 240px;
  }
  summary {
    cursor: pointer;
    font-weight: 650;
  }
  .snippet {
    white-space: pre-wrap;
    font-size: 0.85em;
    background: var(--ncm-surface-2);
    padding: 8px;
    border-radius: 6px;
  }
</style>
