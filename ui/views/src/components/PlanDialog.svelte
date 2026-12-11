<script lang="ts">
  import type { Job, Plan, SettingsArea } from '../api/types';
  import { t } from '../i18n.svelte';
  import { useState } from '../state.svelte';
  import Dialog from './Dialog.svelte';
  import Diff from './Diff.svelte';
  import JobProgress from './JobProgress.svelte';

  let {
    findings,
    profile,
    areas,
    onclose,
  }: {
    findings: string[];
    profile?: Record<string, unknown>;
    areas?: SettingsArea[];
    onclose: () => void;
  } = $props();
  const s = useState();
  let plan = $state<Plan | null>(null);
  let job = $state<Job | null>(null);
  let finished = $state<Job | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let open = $state<Record<string, boolean>>({});

  $effect(() => {
    if (!s.selected) return;
    s.api
      .plan(s.selected, findings, profile, areas)
      .then((p) => (plan = p))
      .catch((e) => (error = s.message(e)));
  });

  async function apply() {
    if (!plan || !s.selected) return;
    if (plan.needs_step_up && !(await s.ensureStepUp())) return;
    busy = true;
    try {
      job = await s.api.apply(s.selected, plan.id);
    } catch (e) {
      error = s.message(e);
    } finally {
      busy = false;
    }
  }

  async function done(j: Job) {
    finished = j;
    await s.refresh();
  }
</script>

<Dialog title={t('fix-preview-title')} {onclose} wide>
  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
  {#if job}
    <JobProgress {job} ondone={done} />
    {#if finished?.state === 'done'}<p class="notice good">{t('fix-done')}</p>{/if}
    {#if finished?.state === 'failed'}<p class="notice bad">{t('fix-failed')}</p>{/if}
  {:else if !plan && !error}
    <p aria-busy="true">{t('loading')}</p>
  {:else if plan}
    {#if plan.changes.length === 0}
      <p class="notice good">{t('fix-preview-empty')}</p>
    {:else}
      <p>{t('fix-preview-text')}</p>
      {#if plan.maintenance}<p class="notice warn">{t('fix-preview-maintenance')}</p>{/if}
      {#each plan.warnings as w (w)}<p class="notice warn">{t(w)}</p>{/each}
      <ul class="changes">
        {#each plan.changes as c (c.id)}
          <li>
            <div class="row spread">
              <div>
                <strong>{t(c.title, c.args)}</strong>
                <div class="muted small"><code>{c.target}</code></div>
              </div>
              {#if c.diff}
                <button
                  class="btn ghost small"
                  aria-expanded={!!open[c.id]}
                  onclick={() => (open[c.id] = !open[c.id])}
                  >{open[c.id] ? t('action-hide') : t('action-details')}</button
                >
              {/if}
            </div>
            {#if open[c.id]}<Diff text={c.diff} />{/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
  {#snippet footer()}
    {#if job}
      <button class="btn primary" onclick={onclose} disabled={!finished}>{t('action-close')}</button
      >
    {:else}
      <button class="btn" onclick={onclose}>{t('action-cancel')}</button>
      <button
        class="btn primary"
        onclick={apply}
        disabled={busy || !plan || plan.changes.length === 0}>{t('action-apply')}</button
      >
    {/if}
  {/snippet}
</Dialog>

<style>
  .changes {
    list-style: none;
    padding: 0;
    margin: 8px 0 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .changes li {
    border: 1px solid var(--ncm-border);
    border-radius: var(--ncm-radius-s);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
</style>
