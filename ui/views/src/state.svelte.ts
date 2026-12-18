// Shared state of the manager views.

import { getContext, setContext } from 'svelte';
import { Api, ApiFailure, type Transport } from './api/client';
import type * as T from './api/types';
import { i18n, pickLanguage, t } from './i18n.svelte';

export type Page =
  | 'overview'
  | 'performance'
  | 'database'
  | 'security'
  | 'logs'
  | 'after_update'
  | 'expert'
  | 'instance_settings'
  | 'install'
  | 'update'
  | 'backups'
  | 'move'
  | 'diagnostics'
  | 'devices'
  | 'activity'
  | 'settings';

export type Theme = 'auto' | 'light' | 'dark';

const KEY = Symbol('ncm-state');

/** How long the first answers may take before the page offers a retry. */
const LOAD_LIMIT = 30_000;

/** Rejects with `timeout` when `work` takes too long. */
function within<R>(work: Promise<R>, ms: number): Promise<R> {
  let timer: ReturnType<typeof setTimeout>;
  const limit = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error('timeout')), ms);
  });
  return Promise.race([work, limit]).finally(() => clearTimeout(timer));
}

export class ManagerState {
  api: Api;
  info = $state<T.Info | null>(null);
  instances = $state<T.InstanceSummary[]>([]);
  selected = $state<string | null>(null);
  detail = $state<T.InstanceDetail | null>(null);
  page = $state<Page>('overview');
  error = $state<string | null>(null);
  toast = $state<string | null>(null);
  loading = $state(true);
  /** The running search for installations. */
  discovery = $state<T.Job | null>(null);
  discoveryError = $state<string | null>(null);
  theme = $state<Theme>((localStorage.getItem('ncm-theme') as Theme) ?? 'auto');
  /** Open step-up request: resolve(true) when confirmed. */
  stepUpRequest = $state<((ok: boolean) => void) | null>(null);

  constructor(transport: Transport) {
    this.api = new Api(transport);
  }

  get current(): T.InstanceSummary | undefined {
    return this.instances.find((i) => i.id === this.selected);
  }

  /** A text for an error from the API or the network. */
  message(e: unknown): string {
    if (e instanceof ApiFailure) return t(e.error.message, e.error.args);
    if (e instanceof Error && i18n.has(`error-${e.message}`)) return t(`error-${e.message}`);
    return t('error-network');
  }

  async load(languageHint?: string | null) {
    this.loading = true;
    this.error = null;
    try {
      this.info = await within(this.api.info(), LOAD_LIMIT);
      i18n.lang = pickLanguage(
        localStorage.getItem('ncm-lang'),
        languageHint,
        this.info.session.language,
        navigator.language,
      );
      await within(this.refresh(), LOAD_LIMIT);
    } catch (e) {
      this.error = this.message(e);
    } finally {
      this.loading = false;
    }
    // The search checks every installation and can take minutes: it runs
    // next to the page and never keeps it from showing.
    if (!this.error && this.instances.length === 0 && this.info?.helper.state === 'ready')
      void this.discover();
  }

  /** Searches for installations, also in `path` if given; they appear as
   * soon as they are found. */
  async discover(path?: string) {
    if (this.discovery) return;
    this.discoveryError = null;
    let finished = 0;
    try {
      const job = await this.api.discover(path);
      this.discovery = job;
      const end = await this.api.follow(job.id, (j) => {
        this.discovery = j;
        const done = j.steps.filter((x) => x.state === 'done' || x.state === 'failed').length;
        if (done !== finished) {
          finished = done;
          this.refresh().catch(() => {});
        }
      });
      if (end.state === 'failed')
        this.discoveryError = end.error ? t(end.error.message, end.error.args) : t('error-generic');
      await this.refresh();
      if (end.state === 'done' && this.instances.length === 0)
        this.discoveryError = t(path ? 'welcome-nothing-in-folder' : 'welcome-nothing-found');
    } catch (e) {
      this.discoveryError = this.message(e);
    } finally {
      this.discovery = null;
    }
  }

  async refresh() {
    this.instances = await this.api.instances();
    if (!this.selected || !this.instances.some((i) => i.id === this.selected)) {
      this.selected = this.instances.find((i) => i.adopted)?.id ?? this.instances[0]?.id ?? null;
    }
    await this.loadDetail();
  }

  async loadDetail() {
    this.detail = this.selected ? await this.api.instance(this.selected) : null;
  }

  async refreshInfo() {
    this.info = await this.api.info();
  }

  notify(text: string) {
    this.toast = text;
    setTimeout(() => {
      if (this.toast === text) this.toast = null;
    }, 4000);
  }

  /** Asks for the password unless it was confirmed in the last minutes. */
  async ensureStepUp(): Promise<boolean> {
    const until = this.info?.session.step_up_until ?? 0;
    if (until > Date.now() / 1000 + 10) return true;
    return new Promise((resolve) => {
      this.stepUpRequest = (ok) => {
        this.stepUpRequest = null;
        resolve(ok);
      };
    });
  }

  setTheme(theme: Theme) {
    this.theme = theme;
    localStorage.setItem('ncm-theme', theme);
  }

  effectiveTheme(): 'light' | 'dark' {
    if (this.theme !== 'auto') return this.theme;
    return window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
}

export function provideState(state: ManagerState) {
  setContext(KEY, state);
}

export function useState(): ManagerState {
  return getContext<ManagerState>(KEY);
}
