<script lang="ts">
  import type { Difference } from '../api/types';
  import { i18n, t } from '../i18n.svelte';
  import { shown } from '../lib/target';

  // Single values, each with what is in effect, what it becomes and, where
  // several files set it, the file the value in effect comes from.

  let { differences }: { differences: Difference[] } = $props();
</script>

{#each differences as d (d.name)}
  {@const named = i18n.has(`difference-${d.name}`)}
  <span class="small"
    >{#if named}{t(`difference-${d.name}`)}{:else}<code>{d.name.replace(/^app:/, '')}</code>{/if}:
    <code>{d.current === null ? t('value-not-set') : shown(d.current)}</code
    >{#if d.source}&nbsp;<span class="muted">({t('value-source', { file: d.source })})</span>{/if} →
    <code>{shown(d.wanted)}</code></span
  >
{/each}

<style>
  code {
    word-break: break-all;
  }
</style>
