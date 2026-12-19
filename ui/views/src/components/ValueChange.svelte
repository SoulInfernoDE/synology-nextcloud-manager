<script lang="ts">
  import type { Difference } from '../api/types';
  import { i18n, t } from '../i18n.svelte';
  import { listChange, shown } from '../lib/target';

  // The current value and the recommendation of one setting, each on a line
  // of its own; for a list, only what the recommendation adds and removes;
  // for a part outside Nextcloud, each value that differs.

  let {
    key,
    current,
    recommended,
    differences = [],
  }: {
    key: string;
    current: string | null | undefined;
    recommended: string;
    differences?: Difference[];
  } = $props();
  const change = $derived(listChange(key, current, recommended));
</script>

{#if differences.length}
  {#each differences as d (d.name)}
    {@const named = i18n.has(`difference-${d.name}`)}
    <span class="small"
      >{#if named}{t(`difference-${d.name}`)}{:else}<code>{d.name.replace(/^app:/, '')}</code>{/if}:
      <code>{d.current === null ? t('value-not-set') : shown(d.current)}</code> →
      <code>{shown(d.wanted)}</code></span
    >
  {/each}
{:else if change}
  {#if change.added.length}
    <span class="small"
      >{t('value-added')}: {#each change.added as a, i (a)}{i ? ', ' : ''}<code>{a}</code
        >{/each}</span
    >
  {/if}
  {#if change.removed.length}
    <span class="small"
      >{t('value-removed')}: {#each change.removed as r, i (r)}{i ? ', ' : ''}<code>{r}</code
        >{/each}</span
    >
  {/if}
  {#if !change.added.length && !change.removed.length}
    <span class="small">{t('value-order-only')}</span>
  {/if}
{:else}
  <span class="small">{t('settings-now')}: <code>{shown(current, key)}</code></span>
  <span class="small">{t('settings-recommended')}: <code>{shown(recommended, key)}</code></span>
{/if}

<style>
  code {
    word-break: break-all;
  }
</style>
