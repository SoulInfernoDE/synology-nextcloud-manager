<script lang="ts">
  import type { Backup, Job } from '../api/types';
  import JobProgress from '../components/JobProgress.svelte';
  import { date, t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  const s = useState();
  let list = $state<Backup[]>([]);
  let job = $state<Job | null>(null);
  let error = $state<string | null>(null);

  async function load() {
    if (!s.selected) return;
    try {
      list = (await s.api.backups(s.selected)).filter((b) => b.items.length > 0);
    } catch (e) {
      error = s.message(e);
    }
  }
  $effect(() => {
    load();
  });

  async function restore(b: Backup) {
    if (!s.selected || !confirm(t('backups-restore-confirm'))) return;
    if (!(await s.ensureStepUp())) return;
    try {
      job = await s.api.restore(s.selected, b.id);
    } catch (e) {
      error = s.message(e);
    }
  }
</script>

<div class="stack">
  <h1>{t('backups-title')}</h1>
  <p class="muted">{t('backups-text')}</p>
  {#if job}<section class="card">
      <JobProgress
        {job}
        ondone={() => {
          s.refresh();
          load();
        }}
      />
    </section>{/if}
  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
  {#if list.length === 0}<p class="notice">{t('backups-empty')}</p>{/if}
  {#each list as b (b.id)}
    <section class="card row spread">
      <div>
        <strong>{date(b.created_at)}</strong>
        <div class="muted small">
          {t('backups-items', { count: b.items.length })}: {b.items.join(', ')}
        </div>
      </div>
      <button class="btn" disabled={!b.restorable} onclick={() => restore(b)}
        >{t('action-undo')}</button
      >
    </section>
  {/each}
</div>
