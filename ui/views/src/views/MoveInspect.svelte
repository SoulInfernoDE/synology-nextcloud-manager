<script lang="ts">
  import type { Job, MoveCheck, MoveInspection, MoveLeftovers } from '../api/types';
  import JobProgress from '../components/JobProgress.svelte';
  import { bytes, date, t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  let { dir = $bindable('') }: { dir?: string } = $props();

  const s = useState();
  let passphrase = $state('');
  let job = $state<Job | null>(null);
  let report = $state<MoveInspection | null>(null);
  let error = $state<string | null>(null);

  const dirOk = $derived(/^\/volume\d+\/[^@#].*\/ncm-move-\d+\/?$/.test(dir.trim()));
  const running = $derived(!!job && (job.state === 'running' || job.state === 'queued'));
  const problems = $derived(report?.checks.filter((c) => c.state === 'critical').length ?? 0);

  /** Arguments of a check, with byte counts readable. */
  function args(c: MoveCheck): Record<string, string> {
    const out: Record<string, string> = { ...(c.args ?? {}) };
    for (const k of ['need', 'free', 'bytes']) if (k in out) out[k] = bytes(Number(out[k]));
    return out;
  }

  // Folders of the old NAS and where they go here (empty: the same).
  type Folders = { webroot: string; data: string; project: string };
  let original = $state<Folders | null>(null);
  let here = $state<Folders>({ webroot: '', data: '', project: '' });

  function pathMap(): Record<string, string> {
    const map: Record<string, string> = {};
    if (!original) return map;
    for (const k of ['webroot', 'data', 'project'] as const) {
      const from = original[k];
      const to = here[k].trim().replace(/\/+$/, '');
      if (from && to && to !== from) map[from] = to;
    }
    return map;
  }

  async function start() {
    error = null;
    report = null;
    try {
      job = await s.api.moveInspect(dir.trim(), passphrase, pathMap());
      passphrase = '';
    } catch (e) {
      error = s.message(e);
    }
  }

  function done(j: Job) {
    if (j.state !== 'done' || !j.result) return;
    report = j.result as unknown as MoveInspection;
    if (Object.keys(pathMap()).length === 0) {
      original = { webroot: report.webroot, data: report.data, project: report.project };
      here = { ...original };
    }
  }

  // Setting the installation up from the checked package.
  let importPass = $state('');
  // Database in the MariaDB 10 package: its root password, used once.
  let databasePass = $state('');
  const databasePackage = $derived(
    report?.checks.some((c) => c.key === 'move-check-mariadb10-login') ?? false,
  );
  let importJob = $state<Job | null>(null);
  let confirmed = $state(false);

  // Settings that still name folders of the old NAS; shown, never changed.
  let leftovers = $state<MoveLeftovers | null>(null);

  function imported(j: Job) {
    leftovers = (j.result?.leftovers as MoveLeftovers | null | undefined) ?? null;
    s.refresh();
  }

  async function startImport() {
    if (!report || problems > 0) return;
    error = null;
    if (!(await s.ensureStepUp())) return;
    try {
      leftovers = null;
      importJob = await s.api.moveImport(
        dir.trim(),
        importPass,
        pathMap(),
        databasePackage ? databasePass : '',
      );
      importPass = '';
      databasePass = '';
      confirmed = false;
    } catch (e) {
      error = s.message(e);
    }
  }
</script>

<section class="card stack">
  <h2>{t('move-inspect-title')}</h2>
  <p class="muted">{t('move-inspect-text')}</p>
  <label class="field"
    >{t('move-inspect-dir')}
    <input
      type="text"
      bind:value={dir}
      placeholder="/volume1/backup/ncm-move-1766000000"
      spellcheck="false"
    />
  </label>
  <label class="field"
    >{t('move-passphrase-or-key')}<input
      type="password"
      autocomplete="off"
      bind:value={passphrase}
    /></label
  >
  <div>
    <button
      class="btn primary"
      onclick={start}
      disabled={!dirOk || passphrase.length < 20 || running}>{t('move-inspect-start')}</button
    >
  </div>
  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
  {#if job}<JobProgress {job} ondone={done} />{/if}

  {#if report}
    <p class="notice {problems > 0 ? 'bad' : 'good'}" role="status">
      {problems > 0 ? t('move-inspect-problems', { count: problems }) : t('move-inspect-fits')}
    </p>
    <ul class="checks">
      {#each report.checks as c, i (i)}
        <li>
          <span class="badge {c.state}">{t(`move-state-${c.state}`)}</span>
          {t(c.key, args(c))}
        </li>
      {/each}
    </ul>
    <h3>{t('move-inspect-holds')}</h3>
    <dl class="facts">
      <dt>{t('move-inspect-made')}</dt>
      <dd>{date(report.created_at)} · {t(`move-kind-${report.kind}`)} · {bytes(report.size)}</dd>
      <dt>{t('move-inspect-nextcloud')}</dt>
      <dd>
        {report.nextcloud_version} · PHP {report.php_version} · {report.database}
        {report.database_version}
      </dd>
      <dt>{t('move-inspect-hostname')}</dt>
      <dd>{report.hostname}{report.hsts ? ' · HSTS' : ''}</dd>
      <dt>{t('move-inspect-paths')}</dt>
      <dd>
        <code>{report.webroot}</code><br /><code>{report.data}</code>{#if report.project}<br /><code
            >{report.project}</code
          >{/if}
      </dd>
      <dt>{t('move-inspect-web')}</dt>
      <dd>{[report.backend, report.php_profile].filter(Boolean).join(' · ')}</dd>
      <dt>{t('move-inspect-program')}</dt>
      <dd>
        {t('move-inspect-program-value', {
          files: report.program_files,
          links: report.program_links,
          size: bytes(report.program_bytes),
          apps: report.apps,
        })}
      </dd>
      <dt>{t('move-inspect-database')}</dt>
      <dd>{bytes(report.database_bytes)}</dd>
      <dt>{t('move-inspect-data')}</dt>
      <dd>
        {t('move-inspect-data-value', {
          files: report.data_files,
          size: bytes(report.data_bytes),
        })}
      </dd>
      <dt>{t('move-inspect-secrets')}</dt>
      <dd>{report.secrets.join(', ') || '–'}</dd>
      <dt>{t('move-inspect-extra')}</dt>
      <dd>
        {[...report.project_files, ...report.blocks, ...report.cron_tasks].join(', ') || '–'}
      </dd>
    </dl>
    {#if original}
      <details class="stack">
        <summary>{t('move-folders-title')}</summary>
        <p class="muted small">{t('move-folders-text')}</p>
        {#each [['webroot', 'move-folders-webroot'], ['data', 'move-folders-data'], ['project', 'move-folders-project']] as [k, label] (k)}
          {#if original[k as keyof Folders]}
            <label class="field"
              >{t(label)} <span class="muted small">({original[k as keyof Folders]})</span>
              <input type="text" bind:value={here[k as keyof Folders]} spellcheck="false" />
            </label>
          {/if}
        {/each}
      </details>
    {/if}
    {#if problems === 0}
      <div class="stack import">
        <h3>{t(report.kind === 'final' ? 'move-import-final-title' : 'move-import-title')}</h3>
        <p class="muted">
          {t(report.kind === 'final' ? 'move-import-final-text' : 'move-import-text')}
        </p>
        <label class="field"
          >{t('move-passphrase-or-key')}<input
            type="password"
            autocomplete="off"
            bind:value={importPass}
          /></label
        >
        {#if databasePackage}
          <label class="field"
            >{t('move-database-root')}<input
              type="password"
              autocomplete="off"
              bind:value={databasePass}
            /><span class="muted small">{t('move-database-root-text')}</span></label
          >
        {/if}
        <label class="check"
          ><input type="checkbox" bind:checked={confirmed} />
          {t('move-import-confirm', { path: report.webroot })}</label
        >
        <div>
          <button
            class="btn primary"
            onclick={startImport}
            disabled={importPass.length < 20 || !confirmed || importJob?.state === 'running'}
            >{t(report.kind === 'final' ? 'move-import-final-start' : 'move-import-start')}</button
          >
        </div>
        {#if importJob}<JobProgress job={importJob} ondone={imported} />{/if}
        {#if leftovers && leftovers.external.length + leftovers.settings.length > 0}
          <div class="notice warn stack">
            <strong>{t('move-leftovers-title')}</strong>
            <span>{t('move-leftovers-text')}</span>
            <ul>
              {#each leftovers.external as e (e.mount + e.path)}
                <li>{t('move-leftovers-external', { mount: e.mount, path: e.path })}</li>
              {/each}
              {#each leftovers.settings as e (e.app + e.key + e.accounts)}
                <li>
                  {t(e.accounts ? 'move-leftovers-accounts' : 'move-leftovers-setting', {
                    app: e.app,
                    key: e.key,
                    count: e.count,
                  })}
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </div>
    {/if}
  {/if}
</section>

<style>
  .checks {
    list-style: none;
    padding: 0;
    margin: 0;
    display: grid;
    gap: 0.4rem;
  }
  .checks .badge {
    margin-right: 0.5rem;
  }
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.3rem 1rem;
    margin: 0;
  }
  .facts dt {
    font-weight: 600;
  }
  .facts dd {
    margin: 0;
    word-break: break-word;
  }
</style>
