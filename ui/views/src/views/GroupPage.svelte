<script lang="ts">
  import type { Finding, Group } from '../api/types';
  import DatabaseAdvice from '../components/DatabaseAdvice.svelte';
  import FindingCard from '../components/FindingCard.svelte';
  import LogEntry from '../components/LogEntry.svelte';
  import LogViewer from '../components/LogViewer.svelte';
  import ImproveDialog from '../components/ImproveDialog.svelte';
  import PlanDialog from '../components/PlanDialog.svelte';
  import { ago, bytes, t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  let { group }: { group: Group } = $props();
  const s = useState();
  let fixing = $state<string[] | null>(null);
  let improving = $state<string[] | null>(null);
  let showOk = $state(false);

  const findings = $derived((s.detail?.findings ?? []).filter((f) => f.group === group));
  const open = $derived(findings.filter((f) => f.severity !== 'ok'));
  const fine = $derived(findings.filter((f) => f.severity === 'ok'));
  // A check about a setting is fixed by that setting's recommendation, so
  // the preview shows exactly that change.
  function fix(f: Finding) {
    // A service of the user's own takes the values of the check's guide.
    if (f.own_service) fixing = [f.id];
    else if (f.settings?.length) improving = f.settings;
    else fixing = [f.id];
  }
  // Messages that already stand above as a finding are not repeated.
  const logs = $derived(
    (s.detail?.observed?.log?.groups ?? []).filter(
      (l) => !l.key || !open.some((f) => f.args?.key === l.key),
    ),
  );
  let error = $state<string | null>(null);
  async function done(seen: boolean, key: string | null = null) {
    if (!s.selected) return;
    error = null;
    try {
      await s.api.logsSeen(s.selected, seen, key);
      // Shown again: only a new look at the logs finds them.
      if (!seen) await s.api.follow((await s.api.check(s.selected)).id, () => {});
      await s.refresh();
    } catch (e) {
      error = s.message(e);
    }
  }
  const adopted = $derived(!!s.current?.adopted);
  const o = $derived(s.detail?.observed);
</script>

<div class="stack">
  <div class="row spread">
    <h1>{t(`group-${group}`)}</h1>
  </div>

  {#if group === 'performance' && o?.runtime}
    <section class="card stats">
      <div>
        <span class="muted small">{t('stat-opcache')}</span><strong
          >{o.runtime.opcache_used_percent?.toFixed(0) ?? '–'} %</strong
        >
      </div>
      <div>
        <span class="muted small">{t('stat-hit-rate')}</span><strong
          >{o.runtime.opcache_hit_rate?.toFixed(1) ?? '–'} %</strong
        >
      </div>
      <div>
        <span class="muted small">{t('stat-interned')}</span><strong
          >{o.runtime.interned_used_percent?.toFixed(0) ?? '–'} %</strong
        >
      </div>
      <div>
        <span class="muted small">{t('stat-apcu')}</span><strong
          >{o.runtime.apcu_used_percent?.toFixed(0) ?? '–'} %</strong
        >
      </div>
      {#if o.redis}<div>
          <span class="muted small">{t('stat-redis')}</span><strong
            >{bytes(o.redis.used_memory)}</strong
          >
        </div>{/if}
    </section>
  {/if}

  {#if group === 'database' && o?.database}
    <section class="card">
      <p class="muted small">{o.database.kind} {o.database.version ?? ''}</p>
      <table>
        <thead
          ><tr><th scope="col">{t('db-table')}</th><th scope="col">{t('db-size')}</th></tr></thead
        >
        <tbody>
          {#each o.database.largest_tables.slice(0, 6) as [name, size], i (i)}
            <tr><td><code>{name}</code></td><td>{bytes(size)}</td></tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}

  {#if open.length === 0}<p class="notice good">{t('findings-empty')}</p>{/if}
  {#if !adopted && open.length > 0}<p class="notice">{t('group-not-adopted')}</p>{/if}
  <!-- Two findings may name the same thing: the position makes them differ. -->
  {#each open as f, i (`${f.id} ${i}`)}
    <FindingCard
      finding={f}
      onfix={adopted ? () => fix(f) : undefined}
      ondone={(key) => done(true, key)}
    />
  {/each}

  {#if group === 'database' && o?.database?.advice?.length}
    <DatabaseAdvice advice={o.database.advice} />
  {/if}

  {#if group === 'logs' && o?.log}
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    <section class="card stack">
      <h2>{t('log-more')}</h2>
      {#if logs.length === 0}<p class="muted">{t('log-more-empty')}</p>{/if}
      <ul class="logs">
        {#each logs as g, i (g.key || i)}
          <li>
            <div class="row spread">
              <span
                ><span class="badge {g.harmless ? 'ok' : g.level === 'error' ? 'critical' : 'info'}"
                  >{t(`log-source-${g.source}`)}</span
                >
                {t('log-count', { count: g.count })}{#if g.harmless}
                  · <span class="muted">{t('log-harmless')}</span>{/if}</span
              >
              {#if g.key}<button class="btn ghost small" onclick={() => done(true, g.key)}
                  >{t('log-done')}</button
                >{/if}
            </div>
            <LogEntry entry={g} />
          </li>
        {/each}
      </ul>
      <p class="small muted">{t('log-done-text')}</p>
      <div class="row">
        {#if o.log.groups.length > 0}
          <button class="btn" onclick={() => done(true)}>{t('log-done-all')}</button>
        {/if}
        {#if o.log.hidden}
          <button class="btn ghost" onclick={() => done(false)}
            >{t('log-show-again', { count: o.log.hidden })}</button
          >
        {/if}
      </div>
    </section>
  {/if}

  {#if group === 'logs'}<LogViewer />{/if}

  {#if fine.length > 0}
    <button class="btn ghost" aria-expanded={showOk} onclick={() => (showOk = !showOk)}
      >{t('overview-ok-count', { count: fine.length })}</button
    >
    {#if showOk}
      {#each fine as f, i (`${f.id} ${i}`)}<FindingCard finding={f} />{/each}
    {/if}
  {/if}
</div>

{#if fixing}<PlanDialog findings={fixing} onclose={() => (fixing = null)} />{/if}
{#if improving}<ImproveDialog
    keys={improving}
    onclose={async () => {
      improving = null;
      await s.refresh();
    }}
  />{/if}

<style>
  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(130px, 1fr));
    gap: 12px;
  }
  .stats div {
    display: flex;
    flex-direction: column;
  }
  .stats strong {
    font-size: 1.4rem;
  }
  .logs {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
</style>
