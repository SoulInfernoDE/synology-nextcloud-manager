<script lang="ts">
  import { t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  const s = useState();
  let password = $state('');
  let otp = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let done = $state(false);
  const helperState = $derived(s.info?.helper.state ?? 'missing');
  const can = $derived(!!s.api.transport.createHelperTask);

  async function setup(e: Event) {
    e.preventDefault();
    if (!s.api.transport.createHelperTask) return;
    busy = true;
    error = null;
    try {
      const task = await s.api.helperTask();
      await s.api.transport.createHelperTask(task, password, otp || undefined);
      password = '';
      done = true;
      await s.load();
    } catch (err) {
      error = s.message(err);
    } finally {
      busy = false;
    }
  }
</script>

<section class="card stack helper" aria-labelledby="helper-title">
  <h2 id="helper-title">{t('helper-title')}</h2>
  <p>{t('helper-text')}</p>
  <p class="notice {helperState === 'ready' ? 'good' : 'warn'}">
    {helperState === 'ready'
      ? t('helper-ready')
      : helperState === 'needs_approval'
        ? t('helper-needs-approval')
        : helperState === 'not_running'
          ? t('helper-not-running')
          : t('helper-missing')}
  </p>
  {#if done}<p class="notice good" role="status">{t('helper-created')}</p>{/if}
  {#if can}
    <form class="stack" onsubmit={setup}>
      <label class="field"
        >{t('helper-password')}<input
          type="password"
          autocomplete="current-password"
          bind:value={password}
          required
        /></label
      >
      <label class="field"
        >{t('helper-otp')}<input
          type="text"
          inputmode="numeric"
          autocomplete="one-time-code"
          bind:value={otp}
        /></label
      >
      {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
      <div>
        <button class="btn primary" type="submit" disabled={busy || !password}
          >{busy ? t('working') : t('action-setup-helper')}</button
        >
      </div>
    </form>
  {:else}
    <p class="muted">{t('helper-only-dsm')}</p>
  {/if}
</section>

<style>
  .helper {
    border-top: 4px solid var(--ncm-warn);
  }
</style>
