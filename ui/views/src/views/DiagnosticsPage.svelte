<script lang="ts">
  import type { DiagnosticReport, Job } from '../api/types';
  import JobProgress from '../components/JobProgress.svelte';
  import { bytes, date, t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  const s = useState();
  let list = $state<DiagnosticReport[]>([]);
  let job = $state<Job | null>(null);
  let error = $state<string | null>(null);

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

  async function create() {
    try {
      job = await s.api.diagnostics();
    } catch (e) {
      error = s.message(e);
    }
  }
</script>

<div class="stack">
  <h1>{t('diag-title')}</h1>
  <p>{t('diag-text')}</p>
  <div>
    <button class="btn primary" onclick={create} disabled={!!job && job.state === 'running'}
      >{t('diag-create')}</button
    >
  </div>
  {#if job}<section class="card"><JobProgress {job} ondone={() => load()} /></section>{/if}
  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
  {#if list.length === 0}<p class="muted">{t('diag-empty')}</p>{/if}
  {#each list as r (r.id)}
    <section class="card row spread">
      <div>
        <strong>{date(r.created_at)}</strong>
        <div class="muted small">
          {bytes(r.size)} · {#if r.verified}<span class="badge ok">{t('diag-verified')}</span>{/if}
        </div>
      </div>
      <button class="btn" onclick={() => s.api.downloadReport(r.file_name)}
        >{t('action-download')}</button
      >
    </section>
  {/each}
</div>
