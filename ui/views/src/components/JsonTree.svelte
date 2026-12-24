<script lang="ts">
  import JsonTree from './JsonTree.svelte';
  import Marked from './Marked.svelte';

  // A JSON value as nested names and values instead of brackets.
  let { value, depth = 0 }: { value: unknown; depth?: number } = $props();

  const nested = (v: unknown): v is object =>
    v !== null && typeof v === 'object' && Object.keys(v).length > 0;
  const plain = (v: unknown): string =>
    v === null || v === '' || (typeof v === 'object' && !nested(v)) ? '–' : String(v);
  const entries = $derived(Object.entries((value ?? {}) as Record<string, unknown>));
  // An entry of a list is called by its own name where it has one.
  const label = (key: string, v: unknown): string => {
    if (!Array.isArray(value)) return key;
    const o = v as Record<string, unknown> | null;
    const name = nested(v) && (o?.name ?? o?.Name ?? o?.id ?? o?.description);
    return typeof name === 'string' && name ? name : `${Number(key) + 1}`;
  };
</script>

<div class="tree" class:inner={depth > 0}>
  {#each entries as [key, v] (key)}
    {#if nested(v)}
      <details open={depth < 2 && entries.length < 6}>
        <summary><Marked text={label(key, v)} /></summary>
        <JsonTree value={v} depth={depth + 1} />
      </details>
    {:else}
      <div class="pair">
        <span class="key">{label(key, v)}</span>
        <span class="value"><Marked text={plain(v)} /></span>
      </div>
    {/if}
  {/each}
</div>

<style>
  .inner {
    margin-left: 14px;
    padding-left: 10px;
    border-left: 1px solid var(--ncm-border);
  }
  summary {
    cursor: pointer;
    font-weight: 600;
    padding: 2px 0;
    overflow-wrap: anywhere;
  }
  .pair {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
    gap: 12px;
    padding: 2px 0;
  }
  .key {
    color: var(--ncm-muted);
    overflow-wrap: anywhere;
  }
  .value {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
