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

  // The app itself: signed in with a DSM account, it is no paired device
  // and is forgotten when it closes.
  const self = s.api.transport.pairing;
  let selfId = $state(self?.id ?? null);
  let selfName = $state('');
  let selfBusy = $state(false);
  self?.name().then((n) => (selfName ||= n));
  async function pairSelf() {
    if (!self || !(await s.ensureStepUp())) return;
    selfBusy = true;
    error = null;
    try {
      const code = (await s.api.pairing()).code;
      await self.pair(code, selfName.trim() || 'App');
      selfId = self.id;
      await s.refreshInfo();
      await load();
    } catch (e) {
      error = typeof e === 'string' ? t(e) : s.message(e);
    } finally {
      selfBusy = false;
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

  {#if self && s.info?.session.mode === 'dsm_session'}
    <section class="card stack">
      <h2>{t('devices-this')}</h2>
      <p>{t('devices-this-session', { user: s.info.session.user })}</p>
      {#if self.problem}<p class="notice warn">
          {t('devices-this-problem', { reason: t(self.problem) })}
        </p>{/if}
      <label class="field"
        >{t('connect-device-name')}<input type="text" maxlength="64" bind:value={selfName} /></label
      >
      <div>
        <button class="btn primary" disabled={selfBusy} onclick={pairSelf}
          >{selfBusy ? t('working') : t('devices-this-pair')}</button
        >
      </div>
    </section>
  {:else if remote && s.info?.session.mode === 'device'}
    <p class="muted">{t('devices-pair-elsewhere')}</p>
  {/if}

  {#if remote && s.info?.session.mode === 'dsm_session'}
    <section class="card stack">
      <h2>{self ? t('devices-pair-other') : t('devices-pair')}</h2>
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
  <section class="card stack">
    <h2>{t('devices-list')}</h2>
    {#if devices.length === 0}
      <p class="muted">{t('devices-empty')}</p>
    {:else}
      <ul class="list">
        {#each devices as d (d.id)}
          <li class="row spread">
            <div>
              <strong>{d.name}</strong> <span class="muted small">({d.user})</span>
              {#if d.id === selfId}<span class="badge ok">{t('devices-this')}</span>{/if}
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
