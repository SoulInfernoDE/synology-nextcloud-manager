<script lang="ts">
  import type { Device, PairingOffer } from '../api/types';
  import { copyText } from '../copy';
  import MessagesCard from '../components/MessagesCard.svelte';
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

  // Empty means "none"; what DSM has as its own address is filled in.
  let internet = $state(s.info?.settings.internet_address ?? s.info?.system.external_address ?? '');
  let internetSaved = $state(false);
  async function saveInternet() {
    if (!s.info || !(await s.ensureStepUp())) return;
    error = null;
    try {
      const saved = await s.api.saveSettings({
        ...s.info.settings,
        internet_address: internet.trim(),
      });
      await s.refreshInfo();
      internet = saved.internet_address ?? internet;
      offer = null;
      internetSaved = true;
      setTimeout(() => (internetSaved = false), 3000);
    } catch (e) {
      error = s.message(e);
    }
  }

  /** The addresses in the pairing code, in the order the app tries them. */
  const ways = $derived.by((): string[] => {
    try {
      const p = JSON.parse(offer?.qr ?? '{}');
      return p.addresses?.length ? p.addresses : p.url ? [new URL(p.url).origin] : [];
    } catch {
      return [];
    }
  });

  let copied = $state(false);
  let copyFailed = $state(false);
  let shown = $state(false);
  async function copyOffer() {
    copied = await copyText(offer?.qr ?? '');
    copyFailed = !copied;
    // Then it can be marked and copied by hand.
    shown ||= copyFailed;
    if (copied) setTimeout(() => (copied = false), 2000);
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
    {#if remote}
      <form
        class="stack"
        onsubmit={(e) => {
          e.preventDefault();
          saveInternet();
        }}
      >
        <label class="field"
          >{t('devices-internet')}<input
            type="text"
            inputmode="url"
            bind:value={internet}
            placeholder="https://nas.example.com:5001"
          /><span class="hint">{t('devices-internet-hint')}</span></label
        >
        <div class="row">
          <button class="btn">{t('action-save')}</button>{#if internetSaved}<span
              class="muted"
              role="status">{t('settings-saved')}</span
            >{/if}
        </div>
      </form>
    {/if}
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
  {/if}
  {#if self && selfId && s.info?.session.mode === 'device'}
    <MessagesCard messages={self.messages} onchange={load} />
  {/if}
  {#if remote && s.info?.session.mode === 'device'}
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
            <div>
              <button class="btn primary" onclick={copyOffer}
                >{copied ? t('settings-db-copied') : t('devices-copy')}</button
              >
            </div>
            {#if copyFailed}<p class="small" role="alert">{t('devices-copy-failed')}</p>{/if}
            <span class="muted small">{t('devices-expires', { date: date(offer.expires_at) })}</span
            >
            <span class="muted small">{t('devices-code')}</span>
            <code class="code">{offer.code}</code>
            <span class="muted small">{t('devices-ways')}</span>
            <ol class="small ways">
              {#each ways as a, i (i)}<li><code>{a}</code></li>{/each}
            </ol>
          </div>
        </div>
        <details bind:open={shown}>
          <summary>{t('devices-text')}</summary>
          <p class="muted small">{t('devices-pair-nas-text')}</p>
          <textarea
            class="code"
            rows="3"
            readonly
            aria-label={t('devices-text')}
            value={offer.qr}
            onfocus={(e) => e.currentTarget.select()}></textarea>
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
              {#if d.notifications}<span class="badge info">{t('messages-badge')}</span>{/if}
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
  .ways {
    margin: 0;
    padding-left: 1.2em;
    word-break: break-all;
  }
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
