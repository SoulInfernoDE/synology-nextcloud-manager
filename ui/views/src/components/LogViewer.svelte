<script lang="ts">
  import { untrack } from 'svelte';
  import type { Job, LogFile, LogLine } from '../api/types';
  import { bytes, date, i18n, t } from '../i18n.svelte';
  import { useState } from '../state.svelte';
  import Dialog from './Dialog.svelte';
  import JobProgress from './JobProgress.svelte';

  // Reads Nextcloud's log, its copies and the web server's logs, the newest
  // entry first, and empties Nextcloud's.

  const s = useState();
  let files = $state<LogFile[]>([]);
  let problem = $state('');
  let file = $state('nextcloud');
  let level = $state(0);
  let search = $state('');
  let names = $state(false);
  let entries = $state<LogLine[]>([]);
  let next = $state<number | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let clearing = $state(false);
  let backup = $state(true);
  let job = $state<Job | null>(null);
  // Only the newest question may fill the list.
  let asked = 0;

  const current = $derived(files.find((f) => f.id === file));
  const own = $derived(files.find((f) => f.id === 'nextcloud'));
  const isCopy = $derived(file.startsWith('copy:'));

  function label(f: LogFile): string {
    const size = bytes(f.size);
    if (f.kind === 'copy' || f.kind === 'rotated')
      return t(`logview-file-${f.kind}`, { name: f.id.slice(5), date: date(f.modified), size });
    return t('logview-file', { name: t(`log-source-${f.kind}`), size });
  }

  async function loadFiles() {
    if (!s.selected) return;
    try {
      const r = await s.api.logFiles(s.selected);
      files = r.files;
      problem = r.problem;
      if (!files.some((f) => f.id === file)) file = files[0]?.id ?? 'nextcloud';
    } catch (e) {
      error = s.message(e);
    }
  }

  async function load(older = false) {
    if (!s.selected || !files.length) return;
    if (names && !(await s.ensureStepUp())) names = false;
    const turn = ++asked;
    busy = true;
    error = null;
    try {
      const page = await s.api.logRead(s.selected, {
        file,
        level,
        search: search.trim(),
        names,
        before: older ? next : null,
      });
      if (turn !== asked) return;
      entries = older ? [...entries, ...page.entries] : page.entries;
      next = page.next ?? null;
    } catch (e) {
      if (turn !== asked) return;
      if (!older) [entries, next] = [[], null];
      error = s.message(e);
    } finally {
      if (turn === asked) busy = false;
    }
  }

  async function restart() {
    await loadFiles();
    await load();
  }
  $effect(() => {
    void s.selected;
    untrack(restart);
  });

  let typing: ReturnType<typeof setTimeout> | undefined;
  function typed() {
    clearTimeout(typing);
    typing = setTimeout(() => load(), 400);
  }

  async function clear() {
    clearing = false;
    if (!s.selected || !(await s.ensureStepUp())) return;
    error = null;
    try {
      job = await s.api.logClear(s.selected, backup);
    } catch (e) {
      error = s.message(e);
    }
  }
  async function cleared(done: Job) {
    if (done.state !== 'done') return;
    job = null;
    s.notify(t('logview-cleared'));
    file = 'nextcloud';
    await restart();
    await s.refresh();
  }

  async function remove() {
    const name = file.slice(5);
    if (!s.selected || !confirm(t('logview-delete-confirm', { name }))) return;
    if (!(await s.ensureStepUp())) return;
    try {
      await s.api.logDelete(s.selected, name);
      file = 'nextcloud';
      await restart();
    } catch (e) {
      error = s.message(e);
    }
  }

  const locale = $derived(i18n.lang === 'de' ? 'de-DE' : 'en-GB');
  const day = (unix: number | null | undefined) =>
    unix ? new Date(unix * 1000).toLocaleDateString(locale, { dateStyle: 'full' }) : '';
  const time = (unix: number) => new Date(unix * 1000).toLocaleTimeString(locale);
  const tone: Record<string, string> = { fatal: 'critical', error: 'critical', warning: 'warning' };
</script>

<section class="card stack" aria-labelledby="logview-title">
  <div class="row spread">
    <h2 id="logview-title">{t('logview-title')}</h2>
    <div class="row">
      <button class="btn ghost small" disabled={busy} onclick={restart}
        >{t('logview-refresh')}</button
      >
      {#if isCopy}
        <button class="btn small" onclick={remove}>{t('logview-delete')}</button>
      {:else if file === 'nextcloud' && own?.size}
        <button class="btn small" onclick={() => (clearing = true)}>{t('logview-clear')}</button>
      {/if}
    </div>
  </div>
  {#if problem}<p class="notice">
      {t(i18n.has(`error-${problem}`) ? `error-${problem}` : 'error-log-config')}
    </p>{/if}
  {#if job}<JobProgress {job} ondone={cleared} />{/if}

  {#if files.length}
    <div class="tools">
      <label class="field"
        >{t('logview-which')}
        <select bind:value={file} onchange={() => load()}>
          {#each files as f (f.id)}<option value={f.id}>{label(f)}</option>{/each}
        </select></label
      >
      <label class="field"
        >{t('logview-level')}
        <select bind:value={level} onchange={() => load()}>
          <option value={0}>{t('logview-level-all')}</option>
          <option value={2}>{t('logview-level-warning')}</option>
          <option value={3}>{t('logview-level-error')}</option>
        </select></label
      >
      <label class="field"
        >{t('logview-search')}
        <input type="search" maxlength="200" bind:value={search} oninput={typed} /></label
      >
    </div>
    <label class="check"
      ><input type="checkbox" bind:checked={names} onchange={() => load()} />
      <span>{t('logview-names')}</span></label
    >
  {/if}
  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}

  <!-- A box of its own: what follows on the page stays within reach. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="list" role="region" aria-labelledby="logview-title" tabindex="0" aria-busy={busy}>
    {#each entries as e, i (i)}
      {#if day(e.time) !== day(entries[i - 1]?.time) && e.time}<h3 class="day">
          {day(e.time)}
        </h3>{/if}
      <details class="entry">
        <summary>
          <span class="when">{e.time ? time(e.time) : '–'}</span>
          <span class="badge {tone[e.level] ?? 'info'}"
            >{t(e.level ? `logview-is-${e.level}` : 'logview-is-text')}</span
          >
          <span class="what"
            >{#if e.app}<strong>{e.app}</strong>&ensp;{/if}{e.message}</span
          >
        </summary>
        <p class="full">{e.message}</p>
        {#if e.details.length}
          <dl>
            {#each e.details as d (d.name)}
              <dt>{t(`logview-detail-${d.name}`)}</dt>
              <dd class:trace={d.name === 'trace'}>{d.value}</dd>
            {/each}
          </dl>
        {/if}
      </details>
    {:else}
      {#if !busy && !error && current}<p class="muted">
          {t(search || level ? 'logview-none-found' : 'logview-empty')}
        </p>{/if}
    {/each}
  </div>
  {#if next !== null}
    <button class="btn" disabled={busy} onclick={() => load(true)}>{t('logview-older')}</button>
  {/if}
  {#if busy}<p class="muted small" role="status">{t('logview-loading')}</p>{/if}
</section>

{#if clearing}
  <Dialog title={t('logview-clear-title')} onclose={() => (clearing = false)}>
    <div class="stack">
      <p>{t('logview-clear-text', { size: bytes(own?.size) })}</p>
      <label class="check"
        ><input type="checkbox" bind:checked={backup} />
        <span>{t('logview-clear-backup')}</span></label
      >
      <p class={backup ? 'muted small' : 'notice warn'}>
        {t(backup ? 'logview-clear-backup-text' : 'logview-clear-gone')}
      </p>
    </div>
    {#snippet footer()}
      <button class="btn" onclick={() => (clearing = false)}>{t('action-cancel')}</button>
      <button class="btn primary" onclick={clear}>{t('logview-clear-now')}</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .tools {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(200px, 100%), 1fr));
    gap: 12px;
  }
  .field {
    min-width: 0;
  }
  .list {
    max-height: 65vh;
    overflow-y: auto;
    padding-right: 6px;
  }
  .day {
    margin: 16px 0 4px;
    font-size: 0.95rem;
  }
  .entry {
    border-top: 1px solid var(--ncm-border);
    padding: 6px 0;
  }
  summary {
    cursor: pointer;
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .when {
    flex: none;
    font-variant-numeric: tabular-nums;
    color: var(--ncm-muted);
  }
  .badge {
    flex: none;
  }
  .what {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .entry[open] .what {
    color: var(--ncm-muted);
  }
  .full,
  dd {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .full {
    margin: 8px 0;
  }
  dl {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 4px 12px;
    margin: 8px 0;
    font-size: 0.9rem;
  }
  dt {
    color: var(--ncm-muted);
  }
  dd {
    margin: 0;
  }
  .trace {
    font-family: ui-monospace, monospace;
    max-height: 240px;
    overflow: auto;
  }
  @media (max-width: 600px) {
    summary {
      flex-wrap: wrap;
    }
    .what {
      flex-basis: 100%;
      white-space: normal;
      overflow-wrap: anywhere;
    }
    dl {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
