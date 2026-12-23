<script lang="ts">
  import { ago, date, t } from '../i18n.svelte';

  // One log message: what it means, when it came and the newest text.

  let {
    entry,
  }: {
    entry: {
      kind?: string;
      sample?: string;
      count: number;
      day?: number;
      first?: number | null;
      last?: number | null;
      site?: string;
    };
  } = $props();
</script>

{#if entry.kind}<p class="small">{t(`log-kind-${entry.kind}`)}</p>{/if}
<p class="small muted">
  {#if entry.last}
    {t('log-last', { ago: ago(entry.last), date: date(entry.last) })}
    {#if entry.first && entry.first !== entry.last}
      · {t('log-first', { date: date(entry.first) })}{/if}
    · {t('log-day', { count: entry.day ?? 0 })}
  {:else}{t('log-no-time')}{/if}
  {#if entry.site}
    · {t(`log-site-${entry.site}`)}{/if}
</p>
{#if entry.sample}<code class="sample">{entry.sample}</code>{/if}

<style>
  p {
    margin: 4px 0;
  }
  .sample {
    display: block;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    margin: 6px 0;
  }
</style>
