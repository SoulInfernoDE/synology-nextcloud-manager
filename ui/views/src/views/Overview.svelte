<script lang="ts">
  import type { Group, Job } from '../api/types';
  import Icon from '../components/Icon.svelte';
  import JobProgress from '../components/JobProgress.svelte';
  import PlanDialog from '../components/PlanDialog.svelte';
  import { ago, t } from '../i18n.svelte';
  import { useState, type Page } from '../state.svelte';

  const s = useState();
  let job = $state<Job | null>(null);
  let planOpen = $state(false);
  let error = $state<string | null>(null);
  const groups: Group[] = ['performance', 'database', 'security', 'logs', 'after_update'];

  const byGroup = $derived.by(() => {
    const map: Record<string, { critical: number; warning: number; info: number; ok: number }> = {};
    for (const g of groups) map[g] = { critical: 0, warning: 0, info: 0, ok: 0 };
    for (const f of s.detail?.findings ?? []) map[f.group] && map[f.group][f.severity]++;
    return map;
  });
  const fixable = $derived(
    (s.detail?.findings ?? []).filter((f) => f.fixable && f.severity !== 'ok'),
  );

  async function check(deep: boolean) {
    if (!s.selected) return;
    error = null;
    try {
      job = await s.api.check(s.selected, deep);
    } catch (e) {
      error = s.message(e);
    }
  }
  async function discover() {
    try {
      job = await s.api.discover();
    } catch (e) {
      error = s.message(e);
    }
  }
  async function adopt(recommended: boolean) {
    if (!s.selected) return;
    try {
      await s.api.adopt(s.selected, recommended ? 'recommended' : undefined);
      await s.refresh();
    } catch (e) {
      error = s.message(e);
    }
  }
  function worst(c: { critical: number; warning: number; info: number; ok: number }): string {
    return c.critical ? 'critical' : c.warning ? 'warning' : c.info ? 'info' : c.ok ? 'ok' : 'none';
  }
</script>

<div class="stack">
  {#if s.instances.length === 0}
    <section class="card hero">
      <h1>{t('overview-empty-title')}</h1>
      <p class="muted">{t('overview-empty-text')}</p>
      <div class="row">
        <button class="btn primary" onclick={() => (s.page = 'install')}
          ><Icon name="install" />{t('overview-install')}</button
        >
        <button class="btn" onclick={discover}><Icon name="refresh" />{t('action-discover')}</button
        >
      </div>
    </section>
  {:else if s.current && s.detail}
    {@const c = s.current}
    <section class="card hero {c.health}">
      <div class="row spread">
        <div>
          <p class="muted small">{t(`overview-kind-${c.kind}`)} · <code>{c.path}</code></p>
          <h1>{c.name}</h1>
          <p>
            {c.version ? t('overview-version', { version: c.version }) : ''}{s.detail.observed
              ?.portal
              ? ` · ${s.detail.observed.portal.fqdn}`
              : ''}
          </p>
        </div>
        <div class="light" aria-label={t(`health-${c.health}`)} role="img">
          <span class="dot"></span>
          <strong>{t(`health-${c.health}`)}</strong>
        </div>
      </div>
      <p class="small muted">
        {t('counts', {
          critical: c.counts.critical,
          warning: c.counts.warning,
          info: c.counts.info,
        })} · {c.checked_at ? t('checked-at', { when: ago(c.checked_at) }) : t('never-checked')}
      </p>
      {#if c.maintenance}<p class="notice warn">{t('overview-maintenance')}</p>{/if}
      {#if c.kind === 'aio'}
        <p class="notice">{t('overview-aio')}</p>
      {:else if !c.adopted}
        <div class="notice">
          <strong>{t('overview-not-adopted')}</strong>
          <p class="small">{t('overview-not-adopted-text')}</p>
          <div class="row">
            <button class="btn primary" onclick={() => adopt(true)}
              >{t('action-adopt-recommended')}</button
            >
            <button class="btn" onclick={() => adopt(false)}>{t('action-adopt')}</button>
          </div>
        </div>
      {/if}
      <div class="row">
        {#if c.adopted && fixable.length > 0}
          <button class="btn primary" onclick={() => (planOpen = true)}
            ><Icon name="check" />{t('action-fix-all')}</button
          >
        {/if}
        <button class="btn" onclick={() => check(false)}
          ><Icon name="refresh" />{t('action-check')}</button
        >
        <button class="btn ghost" onclick={() => check(true)}>{t('action-check-deep')}</button>
      </div>
    </section>

    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    {#if job}
      <section class="card">
        <JobProgress
          {job}
          ondone={async () => {
            await s.refresh();
            job = null;
          }}
        />
      </section>
    {/if}

    <div class="grid">
      {#each groups as g (g)}
        {@const counts = byGroup[g]}
        <button class="card tile {worst(counts)}" onclick={() => (s.page = g as Page)}>
          <span class="icon"><Icon name={g} size={22} /></span>
          <span class="name">{t(`group-${g}`)}</span>
          <span class="small muted"
            >{t('counts', {
              critical: counts.critical,
              warning: counts.warning,
              info: counts.info,
            })}</span
          >
        </button>
      {/each}
    </div>
  {/if}
</div>

{#if planOpen}<PlanDialog
    findings={fixable.map((f) => f.id)}
    onclose={() => (planOpen = false)}
  />{/if}

<style>
  .hero.problem {
    border-top: 4px solid var(--ncm-bad);
  }
  .hero.attention {
    border-top: 4px solid var(--ncm-warn);
  }
  .hero.good {
    border-top: 4px solid var(--ncm-good);
  }
  .light {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 14px;
    border-radius: 999px;
    background: var(--ncm-surface-2);
  }
  .dot {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--ncm-muted);
  }
  .problem .dot {
    background: var(--ncm-bad);
  }
  .attention .dot {
    background: var(--ncm-warn);
  }
  .good .dot {
    background: var(--ncm-good);
  }
  .tile {
    display: grid;
    grid-template-columns: 40px 1fr;
    grid-template-rows: auto auto;
    column-gap: 12px;
    text-align: left;
    cursor: pointer;
    font: inherit;
    color: inherit;
    border-left: 4px solid var(--ncm-border);
  }
  .tile .icon {
    grid-row: 1 / 3;
    width: 40px;
    height: 40px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    background: var(--ncm-accent-soft);
    color: var(--ncm-accent);
  }
  .tile .name {
    font-weight: 650;
  }
  .tile.critical {
    border-left-color: var(--ncm-bad);
  }
  .tile.warning {
    border-left-color: var(--ncm-warn);
  }
  .tile.ok,
  .tile.info {
    border-left-color: var(--ncm-good);
  }
  .tile:hover {
    border-color: var(--ncm-accent);
  }
</style>
