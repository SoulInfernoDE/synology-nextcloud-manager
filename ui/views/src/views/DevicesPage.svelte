<script lang="ts">
  import type { Device, PairingOffer } from '../api/types';
  import Qr from '../components/Qr.svelte';
  import { ago, date, t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  const s = useState();
  let devices = $state<Device[]>([]);
  let offer = $state<PairingOffer | null>(null);
  let error = $state<string | null>(null);
  const remote = $derived(!!s.info?.settings.remote_access);

  async function load() {
    try {
      devices = await s.api.devices();
    } catch (e) {
      error = s.message(e);
    }
  }
  $effect(() => {
    load();
  });

  async function toggle() {
    if (!s.info) return;
    const settings = { ...s.info.settings, remote_access: !remote };
    if (!(await s.ensureStepUp())) return;
    try {
      await s.api.saveSettings(settings);
      await s.refreshInfo();
    } catch (e) {
      error = s.message(e);
    }
  }

  async function pair() {
    if (!(await s.ensureStepUp())) return;
    try {
      offer = await s.api.pairing();
    } catch (e) {
      error = s.message(e);
    }
  }

  async function revoke(d: Device) {
    if (!(await s.ensureStepUp())) return;
    try {
      await s.api.revoke(d.id);
    } catch (e) {
      error = s.message(e);
    }
    await load();
  }
</script>

<div class="stack">
  <h1>{t('devices-title')}</h1>
  <section class="card stack">
    <div class="row spread">
      <h2>{t('devices-remote')}</h2>
      <button
        class="btn {remote ? '' : 'primary'}"
        role="switch"
        aria-checked={remote}
        onclick={toggle}>{remote ? t('on') : t('off')}</button
      >
    </div>
    <p class="muted">{t('devices-remote-text')}</p>
    <p class="notice {remote ? 'warn' : ''}">
      {remote ? t('devices-remote-on') : t('devices-remote-off')}
    </p>
  </section>

  {#if remote && s.info?.session.mode === 'dsm_session'}
    <section class="card stack">
      <h2>{t('devices-pair')}</h2>
      <p class="muted">{t('devices-pair-text')}</p>
      {#if offer}
        <div class="row" style="align-items: flex-start">
          <Qr text={offer.qr} label={t('devices-pair')} />
          <div class="stack">
            <span class="muted small">{t('devices-code')}</span>
            <code class="code">{offer.code}</code>
            <span class="muted small">{t('devices-expires', { date: date(offer.expires_at) })}</span
            >
          </div>
        </div>
        <details>
          <summary>{t('devices-pair-nas')}</summary>
          <p class="muted small">{t('devices-pair-nas-text')}</p>
          <textarea class="code" rows="3" readonly value={offer.qr}></textarea>
          <button class="btn small" onclick={() => navigator.clipboard.writeText(offer?.qr ?? '')}
            >{t('action-copy')}</button
          >
        </details>
      {:else}
        <div><button class="btn primary" onclick={pair}>{t('devices-pair')}</button></div>
      {/if}
    </section>
  {/if}

  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
  <section class="card">
    {#if devices.length === 0}
      <p class="muted">{t('devices-empty')}</p>
    {:else}
      <ul class="list">
        {#each devices as d (d.id)}
          <li class="row spread">
            <div>
              <strong>{d.name}</strong> <span class="muted small">({d.user})</span>
              <div class="muted small">
                {d.last_used ? t('devices-last-used', { when: ago(d.last_used) }) : ''} · {t(
                  'devices-expires',
                  { date: date(d.expires_at) },
                )}
              </div>
            </div>
            <button class="btn danger small" onclick={() => revoke(d)}>{t('action-revoke')}</button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

<style>
  .code {
    font-size: 1.1rem;
    padding: 8px 12px;
    background: var(--ncm-surface-2);
    border-radius: 8px;
    word-break: break-all;
  }
  .list {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
</style>
