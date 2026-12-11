<script lang="ts">
  let { text }: { text: string } = $props();
  const lines = $derived(text.split('\n').filter((l, i, a) => !(i === a.length - 1 && l === '')));
  function kind(l: string): string {
    if (l.startsWith('+++') || l.startsWith('---') || l.startsWith('@@')) return 'meta';
    if (l.startsWith('+')) return 'add';
    if (l.startsWith('-')) return 'del';
    return '';
  }
</script>

<!-- Lines are blocks inside a normal box, so template whitespace never shows. -->
<div class="diff">
  {#each lines as l, i (i)}
    <span class={kind(l)}>{l || ' '}</span>
  {/each}
</div>

<style>
  .diff {
    margin: 0;
    padding: 10px 12px;
    background: var(--ncm-surface-2);
    border: 1px solid var(--ncm-border);
    border-radius: var(--ncm-radius-s);
    overflow-x: auto;
    font-family: var(--ncm-mono);
    font-size: 0.85rem;
    line-height: 1.45;
  }
  .diff span {
    display: block;
    white-space: pre;
  }
  .add {
    color: var(--ncm-good);
  }
  .del {
    color: var(--ncm-bad);
  }
  .meta {
    color: var(--ncm-muted);
  }
</style>
