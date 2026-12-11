<script lang="ts">
  import type { AuditEntry } from '../api/types';
  import { date, t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  const s = useState();
  let list = $state<AuditEntry[]>([]);
  $effect(() => {
    s.api
      .audit()
      .then((l) => (list = l))
      .catch(() => {});
  });
</script>

<div class="stack">
  <h1>{t('activity-title')}</h1>
  <p class="muted">{t('activity-text')}</p>
  <section class="card table-wrap">
    {#if list.length === 0}
      <p class="muted">{t('activity-empty')}</p>
    {:else}
      <table>
        <thead>
          <tr
            ><th scope="col">{t('activity-time')}</th><th scope="col">{t('activity-user')}</th><th
              scope="col">{t('activity-action')}</th
            ><th scope="col">{t('activity-target')}</th><th scope="col">{t('activity-from')}</th><th
              scope="col">{t('activity-result')}</th
            ></tr
          >
        </thead>
        <tbody>
          {#each list as e, i (i)}
            <tr
              ><td>{date(e.time)}</td><td
                >{e.user}
                <div class="muted small">{e.via}</div></td
              ><td>{t(`audit-${e.action}`)}</td><td><code>{e.target}</code></td><td>{e.from}</td><td
                >{e.result}</td
              ></tr
            >
          {/each}
        </tbody>
      </table>
    {/if}
  </section>
</div>

<style>
  .table-wrap {
    overflow-x: auto;
  }
</style>
