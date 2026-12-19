<script lang="ts">
  import type { DeviceMessages } from '../api/client';
  import { t } from '../i18n.svelte';

  // Messages of the manager on this phone or tablet.

  let { messages, onchange }: { messages: DeviceMessages; onchange: () => void } = $props();
  let device = $state<Awaited<ReturnType<DeviceMessages['state']>> | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let sent = $state(false);
  // Android may have taken the permission back.
  const on = $derived(!!device?.active && device.allowed);

  async function look() {
    device = await messages.state().catch(() => null);
  }
  $effect(() => {
    look();
  });

  async function run(work: () => Promise<void>) {
    busy = true;
    error = null;
    sent = false;
    try {
      await work();
    } catch (e) {
      error = t(typeof e === 'string' ? e : 'error-network');
    }
    await look();
    busy = false;
    onchange();
  }
</script>

{#if device?.supported}
  <section class="card stack">
    <div class="row spread">
      <h2>{t('messages-title')}</h2>
      <button
        class="btn {on ? '' : 'primary'}"
        role="switch"
        aria-checked={on}
        disabled={busy || (!on && !device.available)}
        onclick={() => run(on ? messages.off : messages.on)}
        >{busy ? t('working') : on ? t('on') : t('off')}</button
      >
    </div>
    <p class="muted">{t('messages-text')}</p>
    <p class="muted small">{t('messages-privacy')}</p>
    {#if !device.available}<p class="notice warn">{t('error-push-no-google')}</p>{/if}
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    {#if on}
      <div class="row">
        <button
          class="btn small"
          disabled={busy}
          onclick={() =>
            run(async () => {
              await messages.test();
              sent = true;
            })}>{t('messages-test')}</button
        >
        {#if sent}<span class="muted small" role="status">{t('messages-test-sent')}</span>{/if}
      </div>
    {/if}
  </section>
{/if}
