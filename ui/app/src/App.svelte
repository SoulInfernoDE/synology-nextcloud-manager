<script lang="ts">
  import {
    DemoTransport,
    DsmTransport,
    ManagerShell,
    appearance,
    deviceLanguages,
    i18n,
    pickLanguage,
    t,
    type Transport,
  } from '@ncmanager/views';
  import Connect from './Connect.svelte';
  import { TauriTransport, disconnect, followSystem, isTauri, saved } from './tauri';

  const params = new URLSearchParams(location.search);
  const inDsm = params.has('dsm') || location.pathname.includes('/webman/3rdparty/');
  let transport = $state<Transport | null>(null);
  let checking = $state(isTauri());
  i18n.lang = pickLanguage(
    localStorage.getItem('ncm-lang'),
    params.get('lang'),
    ...deviceLanguages(),
  );

  if (isTauri()) followSystem((dark) => appearance.systemIs(dark));

  if (inDsm) {
    transport = new DsmTransport();
  } else if (params.has('demo')) {
    transport = new DemoTransport();
  } else if (isTauri()) {
    saved()
      .then((c) => {
        if (c) transport = new TauriTransport(c);
      })
      .finally(() => (checking = false));
  } else {
    transport = new DemoTransport();
  }

  async function leave() {
    await disconnect();
    transport = null;
  }
</script>

<div class="ncm root" data-theme={appearance.theme}>
  {#if transport}
    {#key transport}
      <ManagerShell {transport} language={params.get('lang')}>
        {#snippet footer()}
          {#if transport?.kind === 'app'}<button class="btn small" onclick={leave}
              >{t('connect-disconnect')}</button
            >{/if}
          {#if transport?.kind === 'demo'}<p class="muted small">{t('connect-demo')}</p>{/if}
        {/snippet}
      </ManagerShell>
    {/key}
  {:else if !checking}
    <Connect
      onconnected={(c) => (transport = new TauriTransport(c))}
      ondemo={() => (transport = new DemoTransport())}
    />
  {/if}
</div>

<style>
  :global(html, body) {
    margin: 0;
    padding: 0;
  }
  .root {
    min-height: 100vh;
  }
</style>
