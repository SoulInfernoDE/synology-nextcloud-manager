<script lang="ts">
  import type { Group, Job, SettingsArea, SettingsReport } from '../api/types';
  import Icon from '../components/Icon.svelte';
  import JobProgress from '../components/JobProgress.svelte';
  import PlanDialog from '../components/PlanDialog.svelte';
  import Improvements from '../components/Improvements.svelte';
  import { ago, t } from '../i18n.svelte';
  import { useState, type Page } from '../state.svelte';

  const s = useState();
  let job = $state<Job | null>(null);
  let report = $state<SettingsReport | null>(null);
  let applyOpen = $state(false);
  const pendingAreas = $derived([
    ...new Set(
      (report?.settings ?? [])
        .filter(
          (x) =>
            !x.applied &&
            (report?.database_managed || report?.database_own || x.area !== 'database'),
        )
        .map((x) => x.area),
    ),
  ] as SettingsArea[]);

  // The settings whose target is not applied yet (adopted installations).
  $effect(() => {
    const id = s.detail?.summary.id;
    const adopted = s.current?.adopted;
    report = null;
    if (id && adopted)
      s.api
        .settingsReport(id)
        .then((r) => (report = r))
        .catch(() => (report = null));
  });
  let folder = $state('');
  let error = $state<string | null>(null);
  const groups: Group[] = ['performance', 'database', 'security', 'logs', 'after_update'];

  const byGroup = $derived.by(() => {
    const map: Record<string, { critical: number; warning: number; info: number; ok: number }> = {};
    for (const g of groups) map[g] = { critical: 0, warning: 0, info: 0, ok: 0 };
    for (const f of s.detail?.findings ?? []) map[f.group] && map[f.group][f.severity]++;
    return map;
  });

  async function check(deep: boolean) {
    if (!s.selected) return;
    error = null;
    try {
      job = await s.api.check(s.selected, deep);
    } catch (e) {
      error = s.message(e);
    }
  }
  async function adopt() {
    if (!s.selected) return;
    try {
      await s.api.adopt(s.selected);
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
  {#if s.discovery}
    <section class="card"><JobProgress job={s.discovery} follow={false} /></section>
  {/if}
  {#if s.discoveryError}
    <p class="notice bad" role="alert">{s.discoveryError}</p>
  {/if}
  {#if s.instances.length === 0 && s.discovery}
    <p class="muted">{t('overview-searching')}</p>
  {:else if s.instances.length === 0}
    <section class="card hero stack">
      <h1>{t('welcome-title')}</h1>
      <p class="muted">{t('welcome-text')}</p>
      <div class="choices">
        <div class="card choice stack">
          <h2><Icon name="refresh" /> {t('welcome-existing')}</h2>
          <p class="small">{t('welcome-existing-text')}</p>
          <ul class="small muted">
            <li>{t('welcome-where-web')}</li>
            <li>{t('welcome-where-docker')}</li>
            <li>{t('welcome-where-other')}</li>
          </ul>
          <button class="btn primary" onclick={() => s.discover()}>{t('action-discover')}</button>
          <form
            class="stack"
            onsubmit={(e) => {
              e.preventDefault();
              if (folder.trim()) s.discover(folder.trim());
            }}
          >
            <label class="field"
              >{t('welcome-folder')}<input
                type="text"
                bind:value={folder}
                placeholder="/volume1/web/nextcloud"
              /><span class="hint">{t('welcome-folder-hint')}</span></label
            >
            <div>
              <button class="btn" type="submit" disabled={!folder.trim()}
                >{t('welcome-folder-search')}</button
              >
            </div>
          </form>
        </div>
        <div class="card choice stack">
          <h2><Icon name="install" /> {t('welcome-new')}</h2>
          <p class="small">{t('welcome-new-text')}</p>
          <div>
            <button class="btn primary" onclick={() => (s.page = 'install')}
              >{t('overview-install')}</button
            >
          </div>
        </div>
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
            <button class="btn primary" onclick={adopt}>{t('action-adopt')}</button>
          </div>
        </div>
      {/if}
      <div class="row">
        <button class="btn" onclick={() => check(false)}
          ><Icon name="refresh" />{t('action-check')}</button
        >
        <button class="btn ghost" onclick={() => check(true)}>{t('action-check-deep')}</button>
      </div>
    </section>

    {#if report && report.not_applied > 0}
      <div class="notice warn row spread">
        <span>{t('settings-not-applied', { count: report.not_applied })}</span>
        <span class="row">
          <button class="btn small" onclick={() => (s.page = 'instance_settings')}
            >{t('settings-open')}</button
          >
          <button class="btn small primary" onclick={() => (applyOpen = true)}
            >{t('settings-apply')}</button
          >
        </span>
      </div>
    {/if}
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

    <!-- A long list: always last, so everything else stays in view. -->
    {#if c.adopted}<Improvements />{/if}
  {/if}
</div>

{#if applyOpen && s.detail?.profile}
  <PlanDialog
    findings={[]}
    profile={s.detail.profile}
    areas={pendingAreas}
    onclose={async () => {
      applyOpen = false;
      await s.refresh();
    }}
  />
{/if}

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
  .choices {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 12px;
  }
  .choice h2 {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 0;
    font-size: 1.1rem;
  }
  .choice ul {
    margin: 0;
    padding-left: 18px;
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
