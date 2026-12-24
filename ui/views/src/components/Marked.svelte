<script lang="ts">
  import { t } from '../i18n.svelte';
  import { PLACEHOLDER } from '../lib/report';

  // Text of a report with its stand-ins for names and addresses marked.
  let { text }: { text: string } = $props();
  const parts = $derived.by(() => {
    const out: { text: string; mark: boolean }[] = [];
    let at = 0;
    for (const m of text.matchAll(PLACEHOLDER)) {
      if (m.index > at) out.push({ text: text.slice(at, m.index), mark: false });
      out.push({ text: m[0], mark: true });
      at = m.index + m[0].length;
    }
    if (at < text.length) out.push({ text: text.slice(at), mark: false });
    return out;
  });
</script>

{#each parts as p, i (i)}{#if p.mark}<mark title={t('report-replaced')}>{p.text}</mark
    >{:else}{p.text}{/if}{/each}

<style>
  mark {
    background: var(--ncm-accent-soft);
    color: var(--ncm-accent);
    border-radius: 4px;
    padding: 0 2px;
  }
</style>
