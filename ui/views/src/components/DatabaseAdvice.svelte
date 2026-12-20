<script lang="ts">
  import type { DatabaseAdvice } from '../api/types';
  import { i18n, t } from '../i18n.svelte';

  // What Nextcloud's own page "Database checks" reports, and which of it
  // means something. Its names are kept, so that both pages can be compared.

  let { advice }: { advice: DatabaseAdvice[] } = $props();
  const names: Record<string, string> = {
    Slow_query_ratio: 'Slow query ratio',
    Sort_rows: 'High sorted-row rate',
    Handler_read_first_rate: 'Full-index-scan rate',
    Handler_read_rnd_rate: 'Fixed-position read rate',
    Handler_read_rnd_next_rate: 'Sequential-row read rate',
  };
  const badge: Record<string, string> = {
    harmless: 'ok',
    earlier: 'ok',
    unindexed: 'info',
    waiting: 'info',
    high: 'info',
    slow: 'warning',
  };
  const number = (n: number, digits = 0) =>
    new Intl.NumberFormat(i18n.lang, { maximumFractionDigits: digits }).format(n);
  const value = (a: DatabaseAdvice) =>
    a.id === 'Slow_query_ratio'
      ? `${number(a.value, 2)} %`
      : t('advice-per-hour', { count: number(a.value) });
  const verdicts = $derived([...new Set(advice.map((a) => a.verdict))]);
</script>

<section class="card stack">
  <h2>{t('advice-title')}</h2>
  <p class="muted small">{t('advice-text')}</p>
  <table>
    <thead
      ><tr
        ><th scope="col">{t('advice-check')}</th><th scope="col">{t('advice-value')}</th><th
          scope="col">{t('advice-meaning')}</th
        ></tr
      ></thead
    >
    <tbody>
      {#each advice as a (a.id)}
        <tr
          ><td lang="en">{names[a.id] ?? a.id}</td><td>{value(a)}</td><td
            ><span class="badge {badge[a.verdict]}">{t(`advice-${a.verdict}`)}</span></td
          ></tr
        >
      {/each}
    </tbody>
  </table>
  {#each verdicts as v (v)}
    <p class="small"><strong>{t(`advice-${v}`)}:</strong> {t(`advice-${v}-why`)}</p>
  {/each}
</section>

<style>
  p {
    margin: 0;
  }
</style>
