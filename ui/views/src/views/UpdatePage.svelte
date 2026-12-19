<script lang="ts">
  import type { Job, UpdateInfo } from '../api/types';
  import JobProgress from '../components/JobProgress.svelte';
  import { t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  const s = useState();
  let info = $state<UpdateInfo | null>(null);
  let backup = $state(true);
  let job = $state<Job | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    if (!s.selected) return;
    s.api
      .updateInfo(s.selected)
      .then((i) => (info = i))
      .catch((e) => (error = s.message(e)));
  });

  async function start() {
    if (!s.selected || !(await s.ensureStepUp())) return;
    try {
      job = await s.api.update(s.selected, backup);
    } catch (e) {
      error = s.message(e);
    }
  }
</script>

<div class="stack">
  <h1>{t('update-title')}</h1>
  {#if job}
    <section class="card"><JobProgress {job} ondone={() => s.refresh()} /></section>
  {:else if info}
    <section class="card stack">
      <dl class="facts">
        <dt>{t('update-current')}</dt>
        <dd>{info.current ?? t('unknown')}</dd>
        <dt>{t('update-next')}</dt>
        <dd>{info.next_major ?? t('none')}</dd>
      </dl>
      <p>{t('update-text')}</p>
      {#each info.blockers as b, i (i)}<p class="notice bad">{t(b)}</p>{/each}
      <label class="row"><input type="checkbox" bind:checked={backup} /> {t('update-backup')}</label
      >
      <div>
        <button
          class="btn primary"
          onclick={start}
          disabled={info.blockers.length > 0 || !s.current?.adopted}>{t('update-start')}</button
        >
      </div>
    </section>
  {/if}
  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
</div>

<style>
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 16px;
    margin: 0;
  }
  .facts dt {
    color: var(--ncm-muted);
  }
  .facts dd {
    margin: 0;
    font-weight: 650;
  }
</style>
