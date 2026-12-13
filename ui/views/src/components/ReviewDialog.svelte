<script lang="ts">
  import type { Importance, SettingState, SettingsArea, SettingsReport } from '../api/types';
  import { t } from '../i18n.svelte';
  import { clone, label, shown, useRecommendation } from '../lib/target';
  import { useState } from '../state.svelte';
  import Dialog from './Dialog.svelte';
  import PlanDialog from './PlanDialog.svelte';

  // Goes through every setting where the installation differs from the
  // recommendation. A working system is left as it is unless a change is
  // worth it: "keep" is the default, only changes that keep data safe or
  // the system stable start out selected. A not yet adopted installation is
  // adopted as it is first; that changes nothing on the NAS.

  let { onclose }: { onclose: () => void } = $props();
  const s = useState();
  let report = $state<SettingsReport | null>(null);
  let take = $state<Record<string, boolean>>({});
  let error = $state<string | null>(null);
  let busy = $state(false);
  let saved = $state<{ count: number; areas: SettingsArea[] } | null>(null);
  let applying = $state(false);

  const order: Importance[] = ['advised', 'useful', 'optional'];
  const items = $derived((report?.settings ?? []).filter((x) => x.own_choice));
  const groups = $derived(
    order
      .map((importance) => ({ importance, list: items.filter((x) => x.importance === importance) }))
      .filter((g) => g.list.length > 0),
  );
  const chosen = $derived(items.filter((x) => take[x.key]));

  $effect(() => {
    void start();
  });

  async function start() {
    const id = s.selected;
    if (!id) return;
    try {
      if (!s.current?.adopted) {
        await s.api.adopt(id);
        await s.refresh();
      }
      report = await s.api.settingsReport(id);
      take = Object.fromEntries(
        report.settings
          .filter((x) => x.own_choice)
          .map((x) => [x.key, x.importance === 'advised' && !x.current_higher]),
      );
    } catch (e) {
      error = s.message(e);
    }
  }

  async function save() {
    if (!report || !s.selected || !s.detail?.profile) return;
    busy = true;
    error = null;
    try {
      const p = clone(s.detail.profile);
      for (const x of chosen) useRecommendation(p, report.recommended, x.key);
      if (chosen.length > 0) {
        const v = await s.api.saveProfile(s.selected, p);
        if (!v.ok) {
          error = v.issues.map((i) => t(i.message, i.args)).join(' ');
          return;
        }
        await s.loadDetail();
      }
      saved = { count: chosen.length, areas: [...new Set(chosen.map((x) => x.area))] };
    } catch (e) {
      error = s.message(e);
    } finally {
      busy = false;
    }
  }

  function why(x: SettingState): string {
    return x.current_higher ? t('review-higher') : t(`review-why-${x.importance}`);
  }
</script>

{#if applying && saved && s.detail?.profile}
  <PlanDialog findings={[]} profile={s.detail.profile} areas={saved.areas} {onclose} />
{:else}
  <Dialog title={t('review-title')} {onclose} wide>
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    {#if saved}
      <p class="notice good" role="status">
        {saved.count > 0 ? t('review-saved', { count: saved.count }) : t('review-kept')}
      </p>
    {:else if !report}
      {#if !error}<p aria-busy="true">{t('loading')}</p>{/if}
    {:else if items.length === 0}
      <p class="notice good">{t('review-none')}</p>
    {:else}
      <p class="muted">{t('review-text')}</p>
      {#each groups as g (g.importance)}
        <section class="stack group" aria-labelledby={`review-${g.importance}`}>
          <h3 id={`review-${g.importance}`}>
            <span class="badge {g.importance === 'advised' ? 'warning' : 'info'}"
              >{t(`review-${g.importance}`)}</span
            >
          </h3>
          {#each g.list as x (x.key)}
            <fieldset class="item">
              <legend><strong>{label(x.key)}</strong></legend>
              <p class="small">
                {t('settings-now')}: <code>{shown(x.current ?? x.target)}</code> ·
                {t('settings-recommended')}: <code>{shown(x.recommended)}</code>
              </p>
              <p class="muted small">{why(x)}</p>
              <div class="row">
                <label class="check"
                  ><input
                    type="radio"
                    name={x.key}
                    checked={!take[x.key]}
                    onchange={() => (take[x.key] = false)}
                  />
                  {t('review-keep')}</label
                >
                <label class="check"
                  ><input
                    type="radio"
                    name={x.key}
                    checked={take[x.key]}
                    onchange={() => (take[x.key] = true)}
                  />
                  {t('review-take')}</label
                >
              </div>
            </fieldset>
          {/each}
        </section>
      {/each}
    {/if}
    {#snippet footer()}
      {#if saved}
        {#if saved.count > 0}
          <button class="btn primary" onclick={() => (applying = true)}
            >{t('review-apply-now')}</button
          >
          <button class="btn" onclick={onclose}>{t('review-apply-later')}</button>
        {:else}
          <button class="btn primary" onclick={onclose}>{t('action-close')}</button>
        {/if}
      {:else if report}
        <button class="btn primary" disabled={busy} onclick={save}
          >{busy
            ? t('working')
            : chosen.length > 0
              ? t('review-save', { count: chosen.length })
              : t('review-keep-all')}</button
        >
        <button class="btn" onclick={onclose}>{t('action-cancel')}</button>
      {/if}
    {/snippet}
  </Dialog>
{/if}

<style>
  .group {
    margin-top: 12px;
  }
  .item {
    border: 1px solid var(--ncm-border);
    border-radius: 8px;
    padding: 8px 12px;
    margin: 0;
  }
  .item legend {
    padding: 0 4px;
  }
  .item p {
    margin: 4px 0;
  }
</style>
