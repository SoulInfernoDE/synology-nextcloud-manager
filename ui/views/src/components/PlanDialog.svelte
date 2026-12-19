<script lang="ts">
  import type { Job, Plan, SettingsArea } from '../api/types';
  import { t } from '../i18n.svelte';
  import { useState } from '../state.svelte';
  import Dialog from './Dialog.svelte';
  import Diff from './Diff.svelte';
  import Differences from './Differences.svelte';
  import JobProgress from './JobProgress.svelte';

  let {
    findings,
    profile,
    areas,
    only,
    onclose,
  }: {
    findings: string[];
    profile?: Record<string, unknown>;
    areas?: SettingsArea[];
    /** A single improvement: only these settings change. */
    only?: string[];
    onclose: () => void;
  } = $props();
  const s = useState();
  let plan = $state<Plan | null>(null);
  let job = $state<Job | null>(null);
  let finished = $state<Job | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let open = $state<Record<string, boolean>>({});
  /** First a PHP profile of its own, instead of changing a shared one. */
  let own = $state(false);
  const sharedWith = $derived(s.detail?.observed?.web_service?.profile_shared_with ?? []);

  $effect(() => {
    if (!s.selected) return;
    plan = null;
    s.api
      .plan(s.selected, findings, profile, areas, own, own ? undefined : only)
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
    {#each plan.warnings as w, i (i)}
      {#if w === 'plan-php-profile-shared'}
        <div class="notice warn">
          <p>{t(w, { sites: sharedWith.join(', ') })}</p>
          <button class="btn small" onclick={() => (own = true)}
            >{t('action-own-php-profile')}</button
          >
        </div>
      {:else}
        <p class="notice warn">{t(w)}</p>
      {/if}
    {/each}
    {#if plan.changes.length === 0}
      <p class="notice good">{t('fix-preview-empty')}</p>
    {:else}
      <p>{t('fix-preview-text')}</p>
      {#if plan.maintenance}<p class="notice warn">{t('fix-preview-maintenance')}</p>{/if}
      {#if own}<p class="notice">{t('own-php-profile-text')}</p>{/if}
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
            {#if c.values?.length}
              <div class="values"><Differences differences={c.values} /></div>
            {/if}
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
  .values {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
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
