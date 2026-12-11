<script lang="ts">
  import { t } from '../i18n.svelte';
  import { useState } from '../state.svelte';
  import Dialog from './Dialog.svelte';

  const s = useState();
  let password = $state('');
  let otp = $state('');
  let needCode = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function confirm(e: Event) {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      await s.api.stepUp(password, otp || undefined);
      await s.refreshInfo();
      password = '';
      s.stepUpRequest?.(true);
    } catch (err) {
      error = s.message(err);
      if (error === t('error-step-up-code-needed')) needCode = true;
    } finally {
      busy = false;
    }
  }
</script>

<Dialog title={t('stepup-title')} onclose={() => s.stepUpRequest?.(false)}>
  <form class="stack" onsubmit={confirm}>
    <p>{t('stepup-text')}</p>
    <label class="field"
      >{t('stepup-password')}<input
        type="password"
        autocomplete="current-password"
        bind:value={password}
        required
      /></label
    >
    <label class="field">
      {t('stepup-otp')}
      <input
        type="text"
        inputmode="numeric"
        autocomplete="one-time-code"
        bind:value={otp}
        aria-describedby="otp-hint"
      />
      <span class="hint" id="otp-hint"
        >{needCode ? t('error-step-up-code-needed') : t('stepup-otp-hint')}</span
      >
    </label>
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    <div class="row" style="justify-content: flex-end">
      <button type="button" class="btn" onclick={() => s.stepUpRequest?.(false)}
        >{t('action-cancel')}</button
      >
      <button type="submit" class="btn primary" disabled={busy || !password}
        >{t('action-confirm')}</button
      >
    </div>
  </form>
</Dialog>
