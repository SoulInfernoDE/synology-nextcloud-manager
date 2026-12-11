<script lang="ts">
  import type { Profile, RedisSources, SettingsArea, ValidationIssue } from '../api/types';
  import PlanDialog from '../components/PlanDialog.svelte';
  import { t } from '../i18n.svelte';
  import { useState } from '../state.svelte';
  import { untrack } from 'svelte';

  // Everyday settings of one installation. The page edits a copy of the
  // profile; "Show changes" plans only the areas that changed, through the
  // same preview, backup, password and undo as every other fix.

  const s = useState();
  const clone = (p: Profile | null | undefined): Profile => JSON.parse(JSON.stringify(p ?? {}));
  let original = $state<Profile>(clone(s.detail?.profile));
  let p = $state<Profile>(clone(s.detail?.profile));
  let sources = $state<RedisSources | null>(null);
  let issues = $state<ValidationIssue[]>([]);
  let error = $state<string | null>(null);
  let externalPassword = $state('');
  let plan = $state<{ profile: Profile; areas: SettingsArea[] } | null>(null);
  let domains = $state(
    ((s.detail?.profile?.nextcloud?.trusted_domains as string[]) ?? []).join('\n'),
  );

  const native = $derived(p.runtime?.kind === 'native');
  const redisOn = $derived(p.cache?.kind !== 'apcu_only');
  const projectManaged = $derived(Boolean(s.detail?.project_managed));
  const pkg = $derived(sources?.candidates.find((c) => c.kind === 'package') ?? null);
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
  });

  $effect(() => {
    s.api
      .redis()
      .then((r) => (sources = r))
      .catch(() => (sources = { candidates: [], package_installed: false }));
  });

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

  // Which settings areas differ from the stored profile.
  function areas(next: Profile): SettingsArea[] {
    const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
    const pick = (x: Profile, paths: string[]) =>
      paths.map((path) => path.split('.').reduce<any>((n, k) => n?.[k], x));
    const out: SettingsArea[] = [];
    const php = [
      'php.memory_limit',
      'php.upload_max_filesize',
      'php.post_max_size',
      'php.max_execution_time',
      'php.max_input_time',
      'php.opcache_memory_mb',
      'php.opcache_interned_strings_mb',
      'php.timezone',
      'php.cli_memory_limit',
    ];
    const nc = [
      'nextcloud.default_phone_region',
      'nextcloud.maintenance_window_start',
      'nextcloud.loglevel',
      'nextcloud.log_rotate_size',
      'nextcloud.cache_path',
      'nextcloud.overwrite_cli_url',
      'nextcloud.trusted_domains',
      'paths.temp',
    ];
    const jobs = ['nextcloud.background_mode', 'cron.interval_minutes'];
    const redis = ['cache', 'php.sessions_in_redis', 'php.extensions'];
    if (!same(pick(original, php), pick(next, php))) out.push('php');
    if (!same(pick(original, nc), pick(next, nc))) out.push('nextcloud');
    if (!same(pick(original, jobs), pick(next, jobs))) out.push('background_jobs');
    if (!same(pick(original, redis), pick(next, redis))) out.push('redis');
    return out;
  }

  async function review() {
    error = null;
    const next = clone(p);
    next.nextcloud.trusted_domains = domains
      .split('\n')
      .map((d) => d.trim())
      .filter(Boolean);
    next.nextcloud.log_rotate_size = Number(next.nextcloud.log_rotate_size) || 0;
    const changed = areas(next);
    if (changed.length === 0) {
      error = t('settings-nothing-changed');
      return;
    }
    try {
      const v = await s.api.validate(next);
      issues = v.issues;
      if (!v.ok) return;
      if (
        next.cache.kind === 'redis_external' &&
        next.cache.external.password &&
        externalPassword
      ) {
        if (!(await s.ensureStepUp())) return;
        await s.api.redisPassword(externalPassword);
        externalPassword = '';
      }
      plan = { profile: next, areas: changed };
    } catch (e) {
      error = s.message(e);
    }
  }

  async function closed() {
    plan = null;
    await s.loadDetail();
    reset();
  }

  const policies = [
    'volatile-lru',
    'allkeys-lru',
    'volatile-lfu',
    'allkeys-lfu',
    'volatile-ttl',
    'noeviction',
  ];
  const databases = Array.from({ length: 16 }, (_, i) => i);
</script>

<div class="stack">
  <h1>{t('settings-page-title')}</h1>
  <p class="muted">{t('settings-page-text')}</p>

  {#if !s.current?.adopted || !s.detail?.profile}
    <p class="notice">{t('expert-not-adopted')}</p>
  {:else}
    <!-- Redis -->
    <section class="card stack" aria-labelledby="redis-h">
      <h2 id="redis-h">{t('settings-redis-title')}</h2>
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
        {/if}
        <label class="choice"
          ><input
            type="radio"
            name="redis-source"
            checked={p.cache.kind === 'redis_external'}
            onchange={() => chooseSource('redis_external')}
          /><span
            ><strong>{t('settings-redis-external')}</strong><span class="muted small"
              >{t('settings-redis-external-text')}</span
            ></span
          ></label
        >
      </fieldset>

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
            {#each pkg.notes as n (n)}<li>{t(n)}</li>{/each}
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
              <span class="muted small">{t('settings-redis-locking-text')}</span></span
            ></label
          >
          <label class="check"
            ><input type="checkbox" bind:checked={p.cache.distributed} />
            <span
              ><strong>{t('settings-redis-distributed')}</strong>
              <span class="muted small">{t('settings-redis-distributed-text')}</span></span
            ></label
          >
          {#if native}
            <label class="check"
              ><input type="checkbox" bind:checked={p.php.sessions_in_redis} />
              <span
                ><strong>{t('settings-redis-sessions')}</strong>
                <span class="muted small">{t('settings-redis-sessions-text')}</span></span
              ></label
            >
          {/if}
          <label class="check"
            ><input type="checkbox" bind:checked={p.cache.local_in_redis} />
            <span
              ><strong>{t('settings-redis-local')}</strong>
              <span class="muted small">{t('settings-redis-local-text')}</span></span
            ></label
          >
        </fieldset>
        <div class="grid-2">
          <label class="field"
            >{t('settings-redis-dbindex')}<select bind:value={p.cache.dbindex}>
              {#each databases as d (d)}<option value={d}>{d}</option>{/each}
            </select><span class="hint">{t('settings-redis-dbindex-hint')}</span></label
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
            {#each sources.candidates as c (c.kind + c.name)}
              <li>
                <strong>{c.name}</strong>
                <span class="badge {c.usable ? 'ok' : 'warning'}">{t(`redis-kind-${c.kind}`)}</span>
                {#if c.version}<span class="muted small">{c.version}</span>{/if}
                {#each c.notes as n (n)}<div class="muted small">{t(n)}</div>{/each}
              </li>
            {/each}
          </ul>
        </details>
      {/if}
    </section>

    <!-- PHP -->
    {#if native}
      <section class="card stack" aria-labelledby="php-h">
        <h2 id="php-h">{t('settings-php-title')}</h2>
        <div class="grid-2">
          <label class="field"
            >{t('settings-php-memory')}<input type="text" bind:value={p.php.memory_limit} /></label
          >
          <label class="field"
            >{t('settings-php-upload')}<input
              type="text"
              bind:value={p.php.upload_max_filesize}
            /><span class="hint">{t('settings-php-upload-hint')}</span></label
          >
          <label class="field"
            >{t('settings-php-post')}<input type="text" bind:value={p.php.post_max_size} /></label
          >
          <label class="field"
            >{t('settings-php-time')}<input
              type="number"
              min="30"
              bind:value={p.php.max_execution_time}
            /></label
          >
          <label class="field"
            >{t('settings-php-opcache')}<input
              type="number"
              min="64"
              bind:value={p.php.opcache_memory_mb}
            /></label
          >
          <label class="field"
            >{t('settings-php-interned')}<input
              type="number"
              min="8"
              bind:value={p.php.opcache_interned_strings_mb}
            /></label
          >
          <label class="field"
            >{t('settings-php-timezone')}<input
              type="text"
              bind:value={p.php.timezone}
              placeholder="Europe/Berlin"
            /><span class="hint">{t('settings-php-timezone-hint')}</span></label
          >
          <label class="field"
            >{t('settings-php-cli-memory')}<input
              type="text"
              bind:value={p.php.cli_memory_limit}
            /></label
          >
        </div>
      </section>
    {/if}

    <!-- Nextcloud -->
    <section class="card stack" aria-labelledby="nc-h">
      <h2 id="nc-h">{t('settings-nc-title')}</h2>
      <div class="grid-2">
        <label class="field"
          >{t('settings-nc-region')}<input
            type="text"
            maxlength="2"
            bind:value={p.nextcloud.default_phone_region}
            placeholder="DE"
          /><span class="hint">{t('settings-nc-region-hint')}</span></label
        >
        <label class="field"
          >{t('settings-nc-window')}<input
            type="number"
            min="0"
            max="23"
            bind:value={p.nextcloud.maintenance_window_start}
          /><span class="hint">{t('settings-nc-window-hint')}</span></label
        >
        <label class="field"
          >{t('settings-nc-loglevel')}<select bind:value={p.nextcloud.loglevel}>
            {#each [0, 1, 2, 3, 4] as l (l)}<option value={l}>{t(`settings-loglevel-${l}`)}</option
              >{/each}
          </select></label
        >
        <label class="field"
          >{t('settings-nc-rotate')}<input
            type="number"
            min="0"
            bind:value={p.nextcloud.log_rotate_size}
          /><span class="hint">{t('settings-nc-rotate-hint')}</span></label
        >
        <label class="field"
          >{t('settings-nc-temp')}<input type="text" bind:value={p.paths.temp} /><span class="hint"
            >{t('settings-nc-temp-hint')}</span
          ></label
        >
        <label class="field"
          >{t('settings-nc-cache-path')}<input
            type="text"
            bind:value={p.nextcloud.cache_path}
          /><span class="hint">{t('settings-nc-cache-path-hint')}</span></label
        >
        <label class="field"
          >{t('settings-nc-url')}<input
            type="text"
            bind:value={p.nextcloud.overwrite_cli_url}
            placeholder="https://cloud.example.com"
          /><span class="hint">{t('settings-nc-url-hint')}</span></label
        >
        <label class="field"
          >{t('settings-nc-domains')}<textarea rows="3" bind:value={domains}></textarea><span
            class="hint">{t('settings-nc-domains-hint')}</span
          ></label
        >
      </div>
    </section>

    <!-- Background jobs -->
    <section class="card stack" aria-labelledby="jobs-h">
      <h2 id="jobs-h">{t('settings-jobs-title')}</h2>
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
      {#if p.nextcloud.background_mode === 'cron'}
        <label class="field narrow"
          >{t('settings-jobs-interval')}<input
            type="number"
            min="1"
            max="60"
            bind:value={p.cron.interval_minutes}
          /></label
        >
      {/if}
    </section>

    <!-- Database: read only -->
    <section class="card stack" aria-labelledby="db-h">
      <h2 id="db-h">{t('settings-db-title')}</h2>
      <p>
        {t('settings-db-type')}: <strong>{dbType || t('unknown')}</strong>
      </p>
      <p class="muted small">{t('settings-db-note')}</p>
    </section>

    {#if issues.length}
      <div class="notice warn" role="alert">
        <strong>{t('expert-issues')}</strong>
        <ul>
          {#each issues as i (i.field + i.message)}<li>
              <span class="badge {i.severity}">{t(`severity-${i.severity}`)}</span>
              {t(i.message, i.args)}
            </li>{/each}
        </ul>
      </div>
    {/if}
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    <div class="row">
      <button class="btn primary" onclick={review}>{t('settings-review')}</button>
      <button class="btn" onclick={reset}>{t('settings-reset')}</button>
    </div>
  {/if}
</div>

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
  .choice span,
  .check span {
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
  .narrow {
    max-width: 240px;
  }
  summary {
    cursor: pointer;
    font-weight: 650;
  }
</style>
