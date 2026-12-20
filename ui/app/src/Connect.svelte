<script lang="ts">
  import { t } from '@ncmanager/views';
  import Scanner from './Scanner.svelte';
  import { canScan } from './scan';
  import {
    connectAccount,
    connectPairing,
    deviceName,
    trustCertificate,
    type Connection,
  } from './tauri';

  let { onconnected, ondemo }: { onconnected: (c: Connection) => void; ondemo: () => void } =
    $props();
  const scan = canScan();
  let scanning = $state(false);
  // On a phone scanning is the shortest way.
  let mode = $state<'account' | 'pair'>(scan ? 'pair' : 'account');
  let url = $state('');
  let user = $state('');
  let password = $state('');
  let otp = $state('');
  let payload = $state('');
  let name = $state('');
  let pair = $state(true);
  deviceName().then((n) => (name ||= n));
  let busy = $state(false);
  let error = $state<string | null>(null);
  let fingerprint = $state<string | null>(null);
  /** The short code: it does not say where the NAS is. */
  const short = $derived(payload.trim() !== '' && !payload.trim().startsWith('{'));

  /** The address as people copy it from the browser: with a path or without `https://`. */
  function address(): string {
    const typed = url.trim();
    try {
      return new URL(/^[a-z]+:\/\//i.test(typed) ? typed : `https://${typed}`).origin;
    } catch {
      return typed;
    }
  }

  function scanned(text: string) {
    scanning = false;
    payload = text;
    submit();
  }

  async function submit(e?: Event) {
    e?.preventDefault();
    scanning = false;
    busy = true;
    error = null;
    try {
      const c =
        mode === 'account'
          ? await connectAccount(
              address(),
              user.trim(),
              password,
              otp || null,
              pair ? name.trim() || 'App' : null,
            )
          : await connectPairing(payload.trim(), name.trim() || 'App', short ? address() : null);
      password = '';
      onconnected(c);
    } catch (err) {
      const key = typeof err === 'string' ? err : String(err);
      if (key.startsWith('certificate:')) {
        fingerprint = key.slice('certificate:'.length);
      } else {
        error = t(key.startsWith('error-') || key.startsWith('connect-') ? key : 'error-network');
      }
    } finally {
      busy = false;
    }
  }
</script>

<main class="connect">
  <form class="card stack" onsubmit={submit}>
    <h1>{t('connect-title')}</h1>
    <div class="row" role="tablist">
      <button
        type="button"
        role="tab"
        class="btn"
        class:primary={mode === 'account'}
        aria-selected={mode === 'account'}
        onclick={() => ((mode = 'account'), (scanning = false))}>{t('connect-mode-account')}</button
      >
      <button
        type="button"
        role="tab"
        class="btn"
        class:primary={mode === 'pair'}
        aria-selected={mode === 'pair'}
        onclick={() => (mode = 'pair')}>{t('connect-mode-pair')}</button
      >
    </div>
    {#if mode === 'account'}
      <label class="field"
        >{t('connect-address')}<input
          type="text"
          inputmode="url"
          autocapitalize="none"
          bind:value={url}
          placeholder="https://nas.example.com:5001"
          required
        /><span class="hint">{t('connect-address-hint')}</span></label
      >
      <label class="field"
        >{t('connect-user')}<input
          type="text"
          bind:value={user}
          autocomplete="username"
          required
        /></label
      >
      <label class="field"
        >{t('connect-password')}<input
          type="password"
          bind:value={password}
          autocomplete="current-password"
          required
        /></label
      >
      <label class="field"
        >{t('connect-otp')}<input
          type="text"
          inputmode="numeric"
          autocomplete="one-time-code"
          bind:value={otp}
        /></label
      >
      <label class="check"
        ><input type="checkbox" bind:checked={pair} />
        <span
          ><strong>{t('connect-pair')}</strong>
          <span class="muted small">{t('connect-pair-text')}</span></span
        ></label
      >
      {#if pair}
        <label class="field"
          >{t('connect-device-name')}<input type="text" bind:value={name} /></label
        >
      {/if}
    {:else}
      {#if scan}
        <p class="muted">{t('connect-scan-phone')}</p>
        {#if scanning}
          <Scanner onfound={scanned} onclose={() => (scanning = false)} />
        {:else}
          <div>
            <button
              type="button"
              class="btn primary"
              disabled={busy}
              onclick={() => ((scanning = true), (error = null))}>{t('connect-scan-button')}</button
            >
          </div>
        {/if}
        <p class="muted small">{t('connect-scan-instead')}</p>
      {:else}
        <p class="muted">{t('connect-scan')}</p>
      {/if}
      <label class="field"
        >{t('connect-code')}<textarea rows="4" bind:value={payload} required></textarea></label
      >
      {#if short}
        <label class="field"
          >{t('connect-address')}<input
            type="text"
            inputmode="url"
            autocapitalize="none"
            bind:value={url}
            placeholder="https://nas.example.com:5001"
            required
          /><span class="hint">{t('connect-code-address')}</span></label
        >
      {/if}
      <label class="field">{t('connect-device-name')}<input type="text" bind:value={name} /></label>
    {/if}
    {#if fingerprint}
      <div class="notice warn" role="alert">
        <p>{t('connect-certificate')}</p>
        <code class="fp"
          >{fingerprint
            .match(/.{1,2}/g)
            ?.join(':')
            .toUpperCase()}</code
        >
        <div class="row">
          <button
            type="button"
            class="btn"
            onclick={async () => {
              await trustCertificate(address(), fingerprint!);
              fingerprint = null;
            }}>{t('connect-certificate-trust')}</button
          >
        </div>
      </div>
    {/if}
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    <div class="row spread">
      <button type="button" class="btn ghost" onclick={ondemo}>{t('connect-demo')}</button>
      <button type="submit" class="btn primary" disabled={busy}
        >{busy ? t('working') : t('connect-button')}</button
      >
    </div>
    <p class="muted small">{t('unofficial')}</p>
  </form>
</main>

<style>
  .connect {
    min-height: 100vh;
    display: grid;
    place-items: center;
    padding: 16px;
  }
  form {
    width: min(460px, 100%);
  }
  .fp {
    display: block;
    word-break: break-all;
    margin: 6px 0;
  }
</style>
