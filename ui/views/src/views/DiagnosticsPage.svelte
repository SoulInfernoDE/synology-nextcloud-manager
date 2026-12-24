<script lang="ts">
  import type { DiagnosticReport, Job } from '../api/types';
  import JobProgress from '../components/JobProgress.svelte';
  import ReportViewer from '../components/ReportViewer.svelte';
  import { bytes, date, t } from '../i18n.svelte';
  import { readReport, type ReportFile } from '../lib/report';
  import { useState } from '../state.svelte';

  const s = useState();
  let list = $state<DiagnosticReport[]>([]);
  let job = $state<Job | null>(null);
  let error = $state<string | null>(null);
  let shown = $state<{ title: string; files: ReportFile[] } | null>(null);
  let opening = $state(false);

  async function load() {
    try {
      list = await s.api.reports();
    } catch (e) {
      error = s.message(e);
    }
  }
  $effect(() => {
    load();
  });

  /** Unpacks a report here, in the browser. */
  async function view(title: string, load: () => Promise<Uint8Array>) {
    opening = true;
    error = null;
    try {
      shown = { title, files: await readReport(await load()) };
    } catch {
      error = t('report-unreadable');
    } finally {
      opening = false;
    }
  }
  async function openFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) await view(file.name, async () => new Uint8Array(await file.arrayBuffer()));
    input.value = '';
  }

  async function create() {
    try {
      job = await s.api.diagnostics();
    } catch (e) {
      error = s.message(e);
    }
  }
</script>

{#if shown}
  <ReportViewer files={shown.files} title={shown.title} onclose={() => (shown = null)} />
{:else}
  <div class="stack">
    <h1>{t('diag-title')}</h1>
    <p>{t('diag-text')}</p>
    <div class="row">
      <button class="btn primary" onclick={create} disabled={!!job && job.state === 'running'}
        >{t('diag-create')}</button
      >
      <label class="btn"
        >{t('report-open-file')}<input
          class="visually-hidden"
          type="file"
          accept=".gz,.tgz,application/gzip"
          onchange={openFile}
        /></label
      >
    </div>
    <p class="muted small">{t('report-open-text')}</p>
    {#if job}<section class="card"><JobProgress {job} ondone={() => load()} /></section>{/if}
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    {#if list.length === 0}<p class="muted">{t('diag-empty')}</p>{/if}
    {#each list as r (r.id)}
      <section class="card row spread">
        <div>
          <strong>{date(r.created_at)}</strong>
          <div class="muted small">
            {bytes(r.size)} · {#if r.verified}<span class="badge ok">{t('diag-verified')}</span
              >{/if}
          </div>
        </div>
        <div class="row">
          <button
            class="btn primary"
            disabled={opening}
            onclick={() =>
              view(t('report-of', { date: date(r.created_at) }), () =>
                s.api.readReport(r.file_name),
              )}>{t('report-view')}</button
          >
          <button class="btn" onclick={() => s.api.downloadReport(r.file_name)}
            >{t('action-download')}</button
          >
        </div>
      </section>
    {/each}
  </div>
{/if}
