<script lang="ts">
  import type { ValidationIssue } from '../api/types';
  import PlanDialog from '../components/PlanDialog.svelte';
  import { t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  const s = useState();
  let text = $state(JSON.stringify(s.detail?.profile ?? {}, null, 2));
  let issues = $state<ValidationIssue[]>([]);
  let message = $state<string | null>(null);
  let error = $state<string | null>(null);
  let planOpen = $state(false);

  // Simple fields for the most changed values; everything else in JSON.
  const fields: [string, string][] = [
    ['php.memory_limit', 'memory_limit'],
    ['php.upload_max_filesize', 'upload_max_filesize'],
    ['php.post_max_size', 'post_max_size'],
    ['php.fpm.max_children', 'pm.max_children'],
    ['php.opcache_memory_mb', 'opcache.memory_consumption'],
    ['database.buffer_pool_size', 'innodb_buffer_pool_size'],
    ['cache.maxmemory', 'redis maxmemory'],
    ['nextcloud.default_phone_region', 'default_phone_region'],
    ['nextcloud.maintenance_window_start', 'maintenance_window_start'],
  ];

  function get(path: string): string {
    try {
      let node: any = JSON.parse(text);
      for (const p of path.split('.')) node = node?.[p];
      return node === undefined || node === null ? '' : String(node);
    } catch {
      return '';
    }
  }

  function set(path: string, value: string) {
    try {
      const obj = JSON.parse(text);
      const parts = path.split('.');
      let node = obj;
      for (const p of parts.slice(0, -1)) node = node[p] ??= {};
      const last = parts[parts.length - 1];
      node[last] = typeof node[last] === 'number' ? Number(value) : value;
      text = JSON.stringify(obj, null, 2);
    } catch {
      error = t('error-invalid');
    }
  }

  async function save() {
    if (!s.selected) return;
    error = null;
    message = null;
    let profile;
    try {
      profile = JSON.parse(text);
    } catch {
      error = t('error-invalid');
      return;
    }
    try {
      const v = await s.api.saveProfile(s.selected, profile);
      issues = v.issues;
      if (v.ok) {
        message = t('expert-saved');
        await s.loadDetail();
      }
    } catch (e) {
      error = s.message(e);
    }
  }
</script>

<div class="stack">
  <h1>{t('expert-title')}</h1>
  <p class="muted">{t('expert-text')}</p>
  {#if !s.current?.adopted}
    <p class="notice">{t('expert-not-adopted')}</p>
  {:else}
    <section class="card grid-2">
      {#each fields as [path, label] (path)}
        <label class="field"
          ><code>{label}</code><input
            type="text"
            value={get(path)}
            onchange={(e) => set(path, (e.currentTarget as HTMLInputElement).value)}
          /></label
        >
      {/each}
    </section>
    <details class="card">
      <summary>{t('expert-raw')}</summary>
      <label class="visually-hidden" for="profile-json">{t('expert-raw')}</label>
      <textarea id="profile-json" rows="24" bind:value={text} spellcheck="false"></textarea>
    </details>
    {#if issues.length}
      <div class="notice warn" role="alert">
        <strong>{t('expert-issues')}</strong>
        <ul>
          {#each issues as i (i.field + i.message)}<li>
              <span class="badge {i.severity}">{t(`severity-${i.severity}`)}</span>
              <code>{i.field}</code>: {t(i.message, i.args)}
            </li>{/each}
        </ul>
      </div>
    {/if}
    {#if message}<p class="notice good" role="status">{message}</p>{/if}
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    <div class="row">
      <button class="btn primary" onclick={save}>{t('action-save')}</button>
      <button class="btn" onclick={() => (planOpen = true)}>{t('action-apply-profile')}</button>
    </div>
  {/if}
</div>

{#if planOpen}<PlanDialog findings={['*']} onclose={() => (planOpen = false)} />{/if}

<style>
  .grid-2 {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 12px;
  }
  summary {
    cursor: pointer;
    font-weight: 650;
  }
  textarea {
    margin-top: 10px;
  }
</style>
