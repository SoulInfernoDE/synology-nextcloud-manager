<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { bytes, t } from '../i18n.svelte';
  import {
    SECTIONS,
    fileKey,
    json,
    overview,
    owner,
    search,
    section,
    type ReportFile,
  } from '../lib/report';
  import JsonTree from './JsonTree.svelte';
  import Marked from './Marked.svelte';

  // A diagnostic report for people: what stands out first, then everything
  // by subject, and a search to look for one's own names before sharing it.

  let { files, title, onclose }: { files: ReportFile[]; title: string; onclose: () => void } =
    $props();
  const LINES = 400;
  let query = $state('');
  let open = $state<string | null>(null);
  let raw = $state(false);
  let whole = $state(false);
  let head = $state<HTMLElement>();
  let shown = $state<HTMLElement>();

  const o = $derived(overview(files));
  const hits = $derived(search(files, query));
  const sections = $derived(
    SECTIONS.map((id) => ({
      id,
      // What has a plain name comes first, the technical rest after it.
      files: files
        .filter((f) => f.path !== '_SUMMARY.txt' && section(f.path) === id)
        .sort((a, b) => Number(!fileKey(a.path)) - Number(!fileKey(b.path))),
    })).filter((s) => s.files.length),
  );
  const file = $derived(files.find((f) => f.path === open));
  const tree = $derived(file ? unwrap(json(file.text)) : undefined);
  const lines = $derived(file ? file.text.split('\n') : []);
  const facts = $derived(
    [
      ['report-dsm', o.dsm],
      ['report-manager', o.manager],
      [
        'report-processor',
        [o.processor, o.cores && t('report-cores', { count: Number(o.cores) })]
          .filter(Boolean)
          .join(', '),
      ],
      ['report-memory', o.memory ? bytes(o.memory) : ''],
      ['report-database', o.databases.join(', ')],
      ['report-redis', o.redis.join(', ')],
    ].filter(([, v]) => v),
  );

  function plainName(path: string): string {
    const key = fileKey(path);
    const who = owner(path);
    if (key) return t(`report-file-${key}`) + (who ? `: ${who}` : '');
    const parts = path.split('/');
    return (who && parts.length > 2 ? `${who}: ` : '') + base(path);
  }
  const base = (path: string): string =>
    path
      .split('/')
      .at(-1)!
      .replace(/\.(json|conf)$/, '');
  /** Names that several files share get the file's own name as well. */
  const shared = $derived.by(() => {
    const count: Record<string, number> = {};
    for (const f of files) count[plainName(f.path)] = (count[plainName(f.path)] ?? 0) + 1;
    return count;
  });
  function name(path: string): string {
    const plain = plainName(path);
    return shared[plain] > 1 && plain !== base(path) ? `${plain} (${base(path)})` : plain;
  }
  /** Answers of DSM without what is wrapped around them. */
  function unwrap(v: unknown): unknown {
    const o = v as Record<string, unknown> | undefined;
    const inner = o && 'success' in o && o.data && typeof o.data === 'object' ? o.data : v;
    return inner && Object.keys(inner).length ? inner : v;
  }
  async function show(path: string) {
    open = open === path ? null : path;
    raw = whole = false;
    await tick();
    shown?.scrollIntoView({ block: 'nearest' });
  }
  async function find(path: string) {
    open = null;
    await show(path);
    shown?.scrollIntoView({ block: 'start' });
  }
  $effect(() => {
    untrack(() => head)?.focus();
  });
</script>

{#snippet content(f: ReportFile)}
  <div class="content" bind:this={shown}>
    <div class="row spread">
      <code class="muted small">{f.path}</code>
      {#if tree !== undefined}<button class="btn ghost small" onclick={() => (raw = !raw)}
          >{t(raw ? 'report-as-list' : 'report-as-text')}</button
        >{/if}
    </div>
    {#if tree !== undefined && !raw}
      <div class="scroll"><JsonTree value={tree} /></div>
    {:else if f.text.trim()}
      <pre class="scroll"><Marked text={(whole ? lines : lines.slice(0, LINES)).join('\n')} /></pre>
      {#if !whole && lines.length > LINES}<button class="btn small" onclick={() => (whole = true)}
          >{t('report-all-lines', { count: lines.length })}</button
        >{/if}
    {:else}<p class="muted">{t('report-file-empty')}</p>{/if}
  </div>
{/snippet}

<div class="stack">
  <div class="row spread">
    <h2 tabindex="-1" bind:this={head}>{title}</h2>
    <button class="btn" onclick={onclose}>{t('report-close')}</button>
  </div>

  <section class="card stack" aria-labelledby="report-overview">
    <h3 id="report-overview">{t('report-overview')}</h3>
    <dl class="facts">
      {#each facts as [key, value] (key)}<div>
          <dt>{t(key)}</dt>
          <dd><Marked text={value} /></dd>
        </div>{/each}
    </dl>
    {#each o.installations as i (i.name + i.container)}
      <div class="installation">
        <div class="row">
          <strong>{i.name}</strong>
          <span class="muted"
            >{t(i.container ? 'report-in-container' : 'report-in-webstation')} · {i.version ||
              t('report-no-answer')}{#if i.php}&nbsp;· PHP {i.php}{/if}</span
          >
          {#if i.maintenance}<span class="badge warning">{t('report-maintenance')}</span>{/if}
          {#if i.errors}<span class="badge warning"
              >{t('report-log-errors', { count: i.errors })}</span
            >{/if}
        </div>
        {#if i.checks.length}
          <details open={o.installations.length === 1}>
            <summary>{t('report-checks', { count: i.checks.length })}</summary>
            <ul class="checks">
              {#each i.checks as c, n (n)}<li>
                  <span class="badge {c.severity === 'error' ? 'critical' : 'warning'}"
                    >{t(`logview-is-${c.severity}`)}</span
                  >
                  <span
                    ><strong>{c.name}</strong>
                    <Marked text={c.text} /></span
                  >
                </li>{/each}
            </ul>
          </details>
        {:else if i.version}<p class="muted small">{t('report-checks-fine')}</p>{/if}
      </div>
    {:else}<p class="muted">{t('report-no-nextcloud')}</p>{/each}
    {#if o.failed.length}
      <details>
        <summary>{t('report-failed', { count: o.failed.length })}</summary>
        <p class="muted small">{t('report-failed-text')}</p>
        <ul class="plain">
          {#each o.failed as path (path)}<li>
              <button class="btn ghost small" onclick={() => find(path)}>{name(path)}</button>
            </li>{/each}
        </ul>
      </details>
    {/if}
  </section>

  <section class="card stack" aria-labelledby="report-private">
    <h3 id="report-private">{t('report-private')}</h3>
    <p>
      {t(o.clean ? 'report-private-clean' : 'report-private-unknown')}
      {t('report-private-text')}
    </p>
    <label class="field"
      >{t('report-search')}<input type="search" bind:value={query} maxlength="100" /></label
    >
    {#if query.trim().length > 1}
      <p role="status" class="notice {hits.length ? '' : 'good'}">
        {hits.length ? t('report-hits', { count: hits.length }) : t('report-no-hits')}
      </p>
      {#if hits.length}
        <ul class="hits">
          {#each hits as h, n (n)}<li>
              <button class="btn ghost small" onclick={() => find(h.path)}
                >{name(h.path)}{#if h.line}, {t('report-line', { line: h.line })}{/if}</button
              >
              {#if h.text}<code>{h.text}</code>{/if}
            </li>{/each}
        </ul>
      {/if}
    {/if}
  </section>

  {#each sections as s (s.id)}
    {@const has = s.files.some((f) => f.path === open)}
    <details class="card" open={has}>
      <summary class="section"
        ><span>{t(`report-section-${s.id}`)}</span>
        <span class="muted small">{t('report-files', { count: s.files.length })}</span></summary
      >
      <p class="muted">{t(`report-section-${s.id}-text`)}</p>
      <ul class="files">
        {#each s.files as f (f.path)}
          <li>
            <button class="entry" aria-expanded={open === f.path} onclick={() => show(f.path)}
              ><span>{name(f.path)}</span>
              <span class="muted small">{f.text.trim() ? bytes(f.size) : t('report-empty')}</span
              ></button
            >
            {#if open === f.path}{@render content(f)}{/if}
          </li>
        {/each}
      </ul>
    </details>
  {/each}
</div>

<style>
  h2:focus {
    outline: none;
  }
  .facts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(220px, 100%), 1fr));
    gap: 12px;
    margin: 0;
  }
  dt {
    color: var(--ncm-muted);
    font-size: 0.9rem;
  }
  dd {
    margin: 0;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .installation {
    border-top: 1px solid var(--ncm-border);
    padding-top: 12px;
  }
  .installation .row {
    flex-wrap: wrap;
  }
  .checks,
  .hits,
  .files,
  .plain {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .checks li {
    display: flex;
    gap: 8px;
    align-items: baseline;
    padding: 6px 0;
    overflow-wrap: anywhere;
  }
  .checks .badge {
    flex: none;
  }
  .hits {
    max-height: 320px;
    overflow: auto;
  }
  .hits code {
    display: block;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    margin: 0 0 8px 10px;
  }
  .section {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    font-weight: 650;
    font-size: 1.05rem;
  }
  summary {
    cursor: pointer;
  }
  .files li {
    border-top: 1px solid var(--ncm-border);
  }
  .entry {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    padding: 8px 4px;
    background: none;
    border: 0;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    overflow-wrap: anywhere;
  }
  .entry:hover {
    background: var(--ncm-surface-2);
  }
  .entry .small {
    flex: none;
  }
  .content {
    padding: 4px 4px 14px;
    scroll-margin-top: 12px;
  }
  .scroll {
    max-height: 60vh;
    overflow: auto;
    margin: 6px 0;
  }
  pre {
    padding: 10px;
    background: var(--ncm-surface-2);
    border-radius: 8px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 0.85rem;
  }
</style>
