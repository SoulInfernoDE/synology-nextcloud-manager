// @ncmanager/views: the views of Manager for Nextcloud as Svelte 5
// components without an app frame. Embed `ManagerShell` with a transport,
// or single views inside your own frame with `provideState`.

import './styles.css';

export { Api, ApiFailure } from './api/client';
export type { RawResponse, DeviceMessages, ThisDevice, Transport } from './api/client';
export { DsmTransport } from './api/dsm';
export { DemoTransport } from './api/demo';
export type * from './api/types';
export { i18n, t, deviceLanguages, pickLanguage, LANGUAGES } from './i18n.svelte';
export { ManagerState, provideState, useState } from './state.svelte';
export type { Page } from './state.svelte';
export { appearance } from './appearance.svelte';
export type { Theme } from './appearance.svelte';

export { default as ManagerShell } from './views/ManagerShell.svelte';
export { default as Overview } from './views/Overview.svelte';
export { default as GroupPage } from './views/GroupPage.svelte';
export { default as InstallWizard } from './views/InstallWizard.svelte';
export { default as UpdatePage } from './views/UpdatePage.svelte';
export { default as BackupsPage } from './views/BackupsPage.svelte';
export { default as DiagnosticsPage } from './views/DiagnosticsPage.svelte';
export { default as DevicesPage } from './views/DevicesPage.svelte';
export { default as ActivityPage } from './views/ActivityPage.svelte';
export { default as SettingsPage } from './views/SettingsPage.svelte';
export { default as ExpertPage } from './views/ExpertPage.svelte';
export { default as HelperSetup } from './views/HelperSetup.svelte';
export { default as FindingCard } from './components/FindingCard.svelte';
export { default as PlanDialog } from './components/PlanDialog.svelte';
export { default as JobProgress } from './components/JobProgress.svelte';
