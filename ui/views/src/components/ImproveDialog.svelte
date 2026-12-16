<script lang="ts">
  import type { Profile, SettingState, SettingsArea, ValidationIssue } from '../api/types';
  import { t } from '../i18n.svelte';
  import { at, clone, label, put, shown, useRecommendation } from '../lib/target';
  import { useState } from '../state.svelte';
  import Dialog from './Dialog.svelte';
  import PlanDialog from './PlanDialog.svelte';

  // Takes the manager's recommendation for some settings, lets the user
  // change a value before the preview, and shows the plan for exactly that.
  // Nothing is saved before the plan is applied: closing the preview leaves
  // the target as it was.

  let { keys, onclose }: { keys: string[]; onclose: () => void } = $props();
  const s = useState();
  let target = $state<{ profile: Profile; areas: SettingsArea[] } | null>(null);
  let draft = $state<Profile | null>(null);
  let states = $state<SettingState[]>([]);
  /** Values the user may type: plain text and numbers. */
  let values = $state<Record<string, string>>({});
  let kinds = $state<Record<string, 'text' | 'number'>>({});
  let issues = $state<ValidationIssue[]>([]);
  let error = $state<string | null>(null);
  let busy = $state(false);

  $effect(() => {
    void prepare();
  });

  async function prepare() {
    if (!s.selected || !s.detail?.profile) return;
    try {
      const report = await s.api.settingsReport(s.selected);
      const p = clone(s.detail.profile);
      states = report.settings.filter((x) => keys.includes(x.key));
      for (const x of states) {
        useRecommendation(p, report.recommended, x.key, x);
        const v = at(p, x.key);
        if (typeof v === 'number' || (typeof v === 'string' && !x.key.startsWith('kept.'))) {
          values[x.key] = String(v);
          kinds[x.key] = typeof v === 'number' ? 'number' : 'text';
        }
      }
      draft = p;
    } catch (e) {
      error = s.message(e);
    }
  }

  async function preview() {
    if (!draft) return;
    busy = true;
    issues = [];
    try {
      const p = clone(draft);
      for (const [key, v] of Object.entries(values)) {
        put(p, key, kinds[key] === 'number' ? Number(v) : v.trim());
      }
      const check = await s.api.validate(p);
      issues = check.issues.filter((i) => i.severity !== 'ok');
      if (!check.ok) return;
      target = { profile: p, areas: [...new Set(states.map((x) => x.area))] };
    } catch (e) {
      error = s.message(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if target}
  <PlanDialog findings={[]} profile={target.profile} areas={target.areas} {onclose} />
{:else}
  <Dialog title={t('improve-title')} {onclose}>
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    {#if !draft && !error}<p aria-busy="true">{t('loading')}</p>{/if}
    {#if draft}
      <p>{t('improve-adjust-text')}</p>
      <ul class="values">
        {#each states as x (x.key)}
          <li>
            <strong>{label(x.key)}</strong>
            <span class="muted small"
              >{t('settings-now')}: {shown(x.current, x.key)} · {t('settings-recommended')}: {shown(
                x.recommended,
                x.key,
              )}</span
            >
            {#if x.key in values}
              <label class="field">
                <span>{t('improve-new-value')}</span>
                <input
                  type={kinds[x.key]}
                  min={kinds[x.key] === 'number' ? 0 : undefined}
                  bind:value={values[x.key]}
                />
              </label>
            {:else}
              <span class="small">{t('improve-new-value')}: {shown(x.recommended, x.key)}</span>
            {/if}
          </li>
        {/each}
      </ul>
      {#if issues.length}
        <div class="notice warn" role="alert">
          <ul>
            {#each issues as i (i.field + i.message)}<li>
                <span class="badge {i.severity}">{t(`severity-${i.severity}`)}</span>
                {t(i.message, i.args)}
              </li>{/each}
          </ul>
        </div>
      {/if}
    {/if}
    {#snippet footer()}
      <button class="btn" onclick={onclose}>{t('action-cancel')}</button>
      <button class="btn primary" onclick={preview} disabled={!draft || busy}
        >{t('improve-preview')}</button
      >
    {/snippet}
  </Dialog>
{/if}

<style>
  .values {
    list-style: none;
    padding: 0;
    margin: 8px 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .values li {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .field {
    display: flex;
    gap: 8px;
    align-items: center;
  }
</style>
