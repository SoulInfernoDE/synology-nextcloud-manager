<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import type { Transport } from '../api/client';
  import Icon from '../components/Icon.svelte';
  import StepUpDialog from '../components/StepUpDialog.svelte';
  import { t } from '../i18n.svelte';
  import { appearance } from '../appearance.svelte';
  import { ManagerState, provideState, type Page } from '../state.svelte';
  import ActivityPage from './ActivityPage.svelte';
  import BackupsPage from './BackupsPage.svelte';
  import DevicesPage from './DevicesPage.svelte';
  import DiagnosticsPage from './DiagnosticsPage.svelte';
  import ExpertPage from './ExpertPage.svelte';
  import InstanceSettings from './InstanceSettings.svelte';
  import GroupPage from './GroupPage.svelte';
  import HelperSetup from './HelperSetup.svelte';
  import InstallWizard from './InstallWizard.svelte';
  import MovePage from './MovePage.svelte';
  import Overview from './Overview.svelte';
  import SettingsPage from './SettingsPage.svelte';
  import UpdatePage from './UpdatePage.svelte';

  let {
    transport,
    language = null,
    footer,
  }: { transport: Transport; language?: string | null; footer?: Snippet } = $props();

  const s = untrack(() => new ManagerState(transport));
  provideState(s);
  // The pages are the app's, the answers the package's: made for each other
  // only in the same version.
  const versions = $derived.by(() => {
    const [app, nas] = [transport.version, s.info?.version];
    if (!app || !nas || app === nas) return null;
    const older = app.localeCompare(nas, 'en', { numeric: true }) < 0;
    return t(older ? 'version-app-older' : 'version-nas-older', { app, nas });
  });
  untrack(() => s.load(language));

  const instancePages: Page[] = [
    'overview',
    'performance',
    'database',
    'security',
    'logs',
    'after_update',
    'instance_settings',
    'expert',
  ];
  const toolPages: Page[] = ['update', 'backups', 'move', 'install', 'diagnostics'];
  const managerPages: Page[] = ['devices', 'activity', 'settings'];
  const navKey: Record<Page, string> = {
    overview: 'nav-overview',
    performance: 'nav-performance',
    database: 'nav-database',
    security: 'nav-security',
    logs: 'nav-logs',
    after_update: 'nav-after-update',
    expert: 'nav-expert',
    instance_settings: 'nav-instance-settings',
    install: 'nav-install',
    update: 'nav-update',
    backups: 'nav-backups',
    move: 'nav-move',
    diagnostics: 'nav-diagnostics',
    devices: 'nav-devices',
    activity: 'nav-activity',
    settings: 'nav-settings',
  };
  const iconName: Record<Page, string> = {
    ...Object.fromEntries(Object.keys(navKey).map((k) => [k, k])),
    update: 'update',
    install: 'install',
    instance_settings: 'sliders',
  } as Record<Page, string>;
  const badge = $derived.by(() => {
    const map: Partial<Record<Page, number>> = {};
    for (const f of s.detail?.findings ?? []) {
      if (f.severity === 'critical' || f.severity === 'warning')
        map[f.group as Page] = (map[f.group as Page] ?? 0) + 1;
    }
    return map;
  });
  let main: HTMLElement | undefined = $state();

  function go(p: Page) {
    s.page = p;
    main?.focus();
  }
</script>

<div class="ncm shell" data-theme={appearance.theme}>
  <nav class="rail" aria-label={t('nav-label')}>
    <div class="brand">
      <svg viewBox="0 0 256 256" width="34" height="34" aria-hidden="true"
        ><rect x="8" y="8" width="240" height="240" rx="56" fill="#2160cc" /><path
          fill="#fff"
          d="M78 178c-23 0-40-16-40-37 0-19 14-34 33-36 5-26 28-45 56-45 25 0 46 15 53 37 2 0 4-1 6-1 22 0 39 17 39 41s-17 41-39 41z"
        /><circle cx="128" cy="140" r="34" fill="#1f5fc4" /><path
          fill="none"
          stroke="#fff"
          stroke-width="12"
          stroke-linecap="round"
          stroke-linejoin="round"
          d="M110 141l13 13 25-27"
        /></svg
      >
      <span>{t('app-name')}</span>
    </div>
    {#if s.instances.length > 1}
      <label class="field small switch">
        <span class="visually-hidden">{t('nav-instance')}</span>
        <select bind:value={s.selected} onchange={() => s.loadDetail()}>
          {#each s.instances as i (i.id)}<option value={i.id}>{i.name}</option>{/each}
        </select>
      </label>
    {/if}
    <ul>
      {#each instancePages as p (p)}
        <li>
          <button
            class:active={s.page === p}
            aria-current={s.page === p ? 'page' : undefined}
            onclick={() => go(p)}
            ><Icon name={iconName[p]} size={18} /><span>{t(navKey[p])}</span>{#if badge[p]}<span
                class="count"
                aria-label={String(badge[p])}>{badge[p]}</span
              >{/if}</button
          >
        </li>
      {/each}
    </ul>
    <p class="section">{t('nav-tools')}</p>
    <ul>
      {#each toolPages as p (p)}
        <li>
          <button
            class:active={s.page === p}
            aria-current={s.page === p ? 'page' : undefined}
            onclick={() => go(p)}
            ><Icon name={iconName[p]} size={18} /><span>{t(navKey[p])}</span></button
          >
        </li>
      {/each}
    </ul>
    <p class="section">{t('nav-manager')}</p>
    <ul>
      {#each managerPages as p (p)}
        <li>
          <button
            class:active={s.page === p}
            aria-current={s.page === p ? 'page' : undefined}
            onclick={() => go(p)}
            ><Icon name={iconName[p]} size={18} /><span>{t(navKey[p])}</span></button
          >
        </li>
      {/each}
    </ul>
    {#if footer}<div class="foot">{@render footer()}</div>{/if}
  </nav>

  <main bind:this={main} tabindex="-1">
    {#if s.loading}
      <p aria-busy="true">{t('loading')}</p>
    {:else if s.error}
      <p class="notice bad" role="alert">{s.error}</p>
      <button
        class="btn"
        onclick={() => {
          s.error = null;
          s.load(language);
        }}>{t('action-retry')}</button
      >
    {:else}
      {#if versions}<p class="notice warn" role="status">{versions}</p>{/if}
      {#if s.info && s.info.helper.state !== 'ready'}<HelperSetup />{/if}
      {#key s.page}
        <svelte:boundary onerror={(e) => console.error(e)}>
          {#if s.page === 'overview'}<Overview />
          {:else if s.page === 'install'}<InstallWizard />
          {:else if s.page === 'update'}<UpdatePage />
          {:else if s.page === 'backups'}<BackupsPage />
          {:else if s.page === 'move'}<MovePage />
          {:else if s.page === 'diagnostics'}<DiagnosticsPage />
          {:else if s.page === 'devices'}<DevicesPage />
          {:else if s.page === 'activity'}<ActivityPage />
          {:else if s.page === 'settings'}<SettingsPage />
          {:else if s.page === 'expert'}<ExpertPage />
          {:else if s.page === 'instance_settings'}<InstanceSettings />
          {:else}<GroupPage group={s.page} />
          {/if}
          {#snippet failed(error, reset)}
            <div class="notice bad stack" role="alert">
              <p>{t('page-failed')}</p>
              <code>{String(error instanceof Error ? error.message : error).split('\n')[0]}</code>
              <div><button class="btn small" onclick={reset}>{t('action-retry')}</button></div>
            </div>
          {/snippet}
        </svelte:boundary>
      {/key}
    {/if}
  </main>

  {#if s.stepUpRequest}<StepUpDialog />{/if}
  {#if s.toast}<div class="toast" role="status">{s.toast}</div>{/if}
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: 250px 1fr;
    min-height: 100vh;
  }
  .rail {
    background: var(--ncm-surface);
    border-right: 1px solid var(--ncm-border);
    padding: 14px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    position: sticky;
    top: 0;
    height: 100vh;
    overflow-y: auto;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 700;
    padding: 4px 8px 10px;
  }
  .switch {
    padding: 0 6px 6px;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .section {
    margin: 10px 10px 2px;
    font-size: 0.76rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--ncm-muted);
  }
  li button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    padding: 8px 10px;
    border-radius: 10px;
    cursor: pointer;
    min-height: 40px;
  }
  li button:hover {
    background: var(--ncm-surface-2);
  }
  li button.active {
    background: var(--ncm-accent-soft);
    color: var(--ncm-accent);
    font-weight: 650;
  }
  li button span:first-of-type {
    flex: 1;
  }
  .count {
    min-width: 22px;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--ncm-warn-soft);
    color: var(--ncm-warn);
    font-size: 0.78rem;
    font-weight: 700;
    text-align: center;
  }
  .foot {
    margin-top: auto;
    padding: 10px 6px 0;
  }
  main {
    padding: 24px clamp(16px, 4vw, 40px);
    max-width: 1100px;
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 16px;
    outline: none;
  }
  .toast {
    position: fixed;
    bottom: 20px;
    right: 20px;
    background: var(--ncm-text);
    color: var(--ncm-surface);
    padding: 10px 16px;
    border-radius: 10px;
  }
  @media (max-width: 760px) {
    .shell {
      grid-template-columns: 1fr;
    }
    .rail {
      position: static;
      height: auto;
      border-right: 0;
      border-bottom: 1px solid var(--ncm-border);
    }
    .rail ul {
      flex-direction: row;
      flex-wrap: wrap;
    }
    .rail li button span:first-of-type {
      flex: none;
    }
  }
</style>
