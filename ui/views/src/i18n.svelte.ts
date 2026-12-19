// Texts come only from the locale catalogs (Fluent). English is the base
// and the fallback for every missing text.

import { FluentBundle, FluentResource, type FluentVariable } from '@fluent/bundle';
import { negotiateLanguages } from '@fluent/langneg';
import en from '../../../locales/en/manager.ftl?raw';
import de from '../../../locales/de/manager.ftl?raw';

export const LANGUAGES = ['en', 'de'] as const;
export type Language = (typeof LANGUAGES)[number];

const sources: Record<Language, string> = { en, de };

function bundle(lang: Language): FluentBundle {
  const b = new FluentBundle(lang, { useIsolating: false });
  const errors = b.addResource(new FluentResource(sources[lang]));
  if (errors.length) console.warn(`locale ${lang}:`, errors);
  return b;
}

const bundles: Record<Language, FluentBundle> = { en: bundle('en'), de: bundle('de') };

/** DSM's language codes (ger, enu) and browser codes to ours. */
export function pickLanguage(...wanted: (string | null | undefined)[]): Language {
  const map: Record<string, string> = { ger: 'de', enu: 'en', deu: 'de' };
  const list = wanted.filter((w): w is string => !!w).map((w) => map[w] ?? w);
  const [best] = negotiateLanguages(list, [...LANGUAGES], {
    defaultLocale: 'en',
    strategy: 'lookup',
  });
  return (best as Language) ?? 'en';
}

/** The languages this device is set to; the desktop app names them itself
 * where the web view knows less. */
export function deviceLanguages(): string[] {
  const told = (window as { __NCM_LANGUAGES__?: unknown }).__NCM_LANGUAGES__;
  if (Array.isArray(told) && told.length) return told.map(String);
  return [...(navigator.languages ?? [navigator.language])];
}

class I18n {
  lang = $state<Language>('en');

  t = (key: string, args?: Record<string, FluentVariable | undefined | null>): string => {
    const clean: Record<string, FluentVariable> = {};
    for (const [k, v] of Object.entries(args ?? {}))
      if (v !== undefined && v !== null) clean[k] = v;
    for (const l of [this.lang, 'en'] as Language[]) {
      const msg = bundles[l].getMessage(key);
      if (msg?.value) return bundles[l].formatPattern(msg.value, clean, []);
    }
    return key;
  };

  /** Whether a text exists (e.g. optional explanations). */
  has = (key: string): boolean =>
    !!bundles[this.lang].getMessage(key) || !!bundles.en.getMessage(key);
}

export const i18n = new I18n();
export const t = i18n.t;

/** A time like "5 minutes ago". */
export function ago(unix: number | null | undefined): string {
  if (!unix) return t('never-checked');
  const s = Math.max(0, Date.now() / 1000 - unix);
  if (s < 60) return t('just-now');
  if (s < 3600) return t('minutes-ago', { count: Math.floor(s / 60) });
  if (s < 86400) return t('hours-ago', { count: Math.floor(s / 3600) });
  return t('days-ago', { count: Math.floor(s / 86400) });
}

export function date(unix: number): string {
  return new Date(unix * 1000).toLocaleString(i18n.lang === 'de' ? 'de-DE' : 'en-GB', {
    dateStyle: 'medium',
    timeStyle: 'short',
  });
}

export function bytes(n: number | null | undefined): string {
  if (n === null || n === undefined) return '–';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let v = n;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toLocaleString(i18n.lang === 'de' ? 'de-DE' : 'en-GB', { maximumFractionDigits: 1 })} ${units[i]}`;
}
