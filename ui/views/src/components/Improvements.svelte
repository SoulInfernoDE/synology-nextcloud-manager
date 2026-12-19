<script lang="ts">
  import ValueChange from './ValueChange.svelte';
  import type { Importance, SettingState, SettingsReport } from '../api/types';
  import { i18n, t } from '../i18n.svelte';
  import { label } from '../lib/target';
  import { useState } from '../state.svelte';
  import GuideBox from './GuideBox.svelte';
  import ImproveDialog from './ImproveDialog.svelte';

  // The settings where the installation differs from the manager's
  // recommendation, one by one. Adopting changed nothing; each improvement
  // is applied on its own with a preview of exactly that change, or kept.

  const s = useState();
  let report = $state<SettingsReport | null>(null);
  let applying = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let guided = $state<string | null>(null);
  let error = $state<string | null>(null);

  async function load() {
    const id = s.selected;
    if (!id || !s.current?.adopted) {
      report = null;
      return;
    }
    try {
      report = await s.api.settingsReport(id);
    } catch {
      report = null;
    }
  }
  $effect(() => {
    void s.detail?.summary.id;
    void load();
  });

  const order: Importance[] = ['advised', 'useful', 'optional'];
  const open = $derived(
    (report?.settings ?? []).filter(
      (x) =>
        x.own_choice &&
        !x.in_place &&
        !x.kept &&
        !(x.current_higher && x.importance === 'optional'),
    ),
  );
  const groups = $derived(
    order
      .map((importance) => ({ importance, list: open.filter((x) => x.importance === importance) }))
      .filter((g) => g.list.length > 0),
  );
  const keptCount = $derived((report?.settings ?? []).filter((x) => x.own_choice && x.kept).length);

  async function keep(x: SettingState) {
    if (!s.selected) return;
    busy = x.key;
    error = null;
    try {
      await s.api.keep(s.selected, x.key);
      await load();
    } catch (e) {
      error = s.message(e);
    } finally {
      busy = null;
    }
  }

  function why(x: SettingState): string {
    if (x.over_ram)
      return t(x.key === 'php.cli_memory_limit' ? 'review-over-ram-cli' : 'review-over-ram');
    const own = `improve-why-${x.key.replace(/[._]/g, '-')}`;
    if (i18n.has(own)) return t(own);
    return x.current_higher ? t('review-higher') : t(`review-why-${x.importance}`);
  }
</script>

{#if report}
  <section class="card stack" aria-labelledby="improve-h">
    <div class="row spread">
      <h2 id="improve-h">{t('improve-heading')}</h2>
      {#if open.length > 0}<span class="badge info">{open.length}</span>{/if}
    </div>
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    {#if open.length === 0}
      <p class="muted">{t('improve-none')}</p>
    {:else}
      <p class="muted small">{t('improve-text')}</p>
      {#each groups as g (g.importance)}
        <details class="group" open={g.importance !== 'optional'}>
          <summary>
            <span class="badge {g.importance === 'advised' ? 'warning' : 'info'}"
              >{t(`review-${g.importance}`)}</span
            >
            <span class="muted small">{g.list.length}</span>
          </summary>
          <ul class="items">
            {#each g.list as x (x.key)}
              <li>
                <div class="what">
                  <strong>{label(x.key)}</strong>
                  <ValueChange
                    key={x.key}
                    current={x.current ?? x.target}
                    recommended={x.recommended}
                    differences={x.differences}
                  />
                  <span class="muted small">{why(x)}</span>
                  {#if x.guide && guided === x.key}<GuideBox guide={x.guide} />{/if}
                </div>
                <div class="row actions">
                  {#if x.guide}
                    <button
                      class="btn small"
                      aria-expanded={guided === x.key}
                      onclick={() => (guided = guided === x.key ? null : x.key)}
                      >{guided === x.key ? t('guide-hide') : t('guide-show')}</button
                    >
                  {:else}
                    <button class="btn small primary" onclick={() => (applying = x.key)}
                      >{t('improve-apply')}</button
                    >
                  {/if}
                  <button class="btn small" disabled={busy === x.key} onclick={() => keep(x)}
                    >{t('review-keep')}</button
                  >
                </div>
              </li>
            {/each}
          </ul>
        </details>
      {/each}
    {/if}
    {#if keptCount > 0}<p class="muted small">{t('improve-kept', { count: keptCount })}</p>{/if}
  </section>
{/if}

{#if applying}
  <ImproveDialog
    keys={[applying]}
    onclose={async () => {
      applying = null;
      await s.refresh();
      await load();
    }}
  />
{/if}

<style>
  .group summary {
    cursor: pointer;
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 4px 0;
  }
  .items {
    list-style: none;
    padding: 0;
    margin: 4px 0 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .items li {
    display: flex;
    gap: 12px;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    border: 1px solid var(--ncm-border);
    border-radius: 8px;
    padding: 8px 12px;
  }
  .what {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1 1 320px;
  }
  .actions {
    flex: 0 0 auto;
  }
</style>
