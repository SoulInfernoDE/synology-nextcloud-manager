<script lang="ts">
  import { i18n, LANGUAGES, t, type Language } from '../i18n.svelte';
  import { appearance, type Theme } from '../appearance.svelte';
  import { useState } from '../state.svelte';

  const s = useState();
  let drift = $state(s.info?.settings.drift_check_hours ?? 6);
  let days = $state(s.info?.settings.device_lifetime_days ?? 90);
  let lang = $state<string>(localStorage.getItem('ncm-lang') ?? 'auto');
  let saved = $state(false);
  let error = $state<string | null>(null);

  async function save() {
    if (!s.info) return;
    error = null;
    if (!(await s.ensureStepUp())) return;
    try {
      await s.api.saveSettings({
        ...s.info.settings,
        drift_check_hours: Number(drift),
        device_lifetime_days: Number(days),
      });
      await s.refreshInfo();
      saved = true;
      setTimeout(() => (saved = false), 3000);
    } catch (e) {
      error = s.message(e);
    }
  }

  function setLanguage(value: string) {
    lang = value;
    if (value === 'auto') {
      localStorage.removeItem('ncm-lang');
      s.applyLanguage();
    } else {
      localStorage.setItem('ncm-lang', value);
      i18n.lang = value as Language;
    }
  }
</script>

<div class="stack">
  <h1>{t('settings-title')}</h1>
  <section class="card stack">
    <label class="field">
      {t('settings-drift')}
      <select bind:value={drift}>
        <option value={0}>{t('settings-drift-off')}</option>
        {#each [1, 3, 6, 12, 24] as h (h)}<option value={h}
            >{h} {t('settings-drift-hours', { count: h })}</option
          >{/each}
      </select>
      <span class="hint">{t('settings-drift-hint')}</span>
    </label>
    <label class="field"
      >{t('settings-device-days')}<input type="number" min="1" max="365" bind:value={days} /></label
    >
    <div class="row">
      <button class="btn primary" onclick={save}>{t('action-save')}</button>{#if saved}<span
          class="muted"
          role="status">{t('settings-saved')}</span
        >{/if}
    </div>
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
  </section>
  <section class="card stack">
    <label class="field">
      {t('settings-theme')}
      <select
        value={appearance.choice}
        onchange={(e) => appearance.choose((e.currentTarget as HTMLSelectElement).value as Theme)}
      >
        <option value="auto">{t('settings-theme-auto')}</option>
        <option value="light">{t('settings-theme-light')}</option>
        <option value="dark">{t('settings-theme-dark')}</option>
      </select>
    </label>
    <label class="field">
      {t('settings-language')}
      <select
        value={lang}
        onchange={(e) => setLanguage((e.currentTarget as HTMLSelectElement).value)}
      >
        <option value="auto"
          >{s.api.transport.kind === 'app'
            ? t('settings-language-device')
            : t('settings-language-auto')}</option
        >
        {#each LANGUAGES as l (l)}<option value={l}>{l === 'de' ? 'Deutsch' : 'English'}</option
          >{/each}
      </select>
    </label>
  </section>
  {#if s.info}
    <section class="card">
      <h2>{t('settings-about')}</h2>
      <p>
        {t('app-name')} · {t('settings-version', { version: s.info.version })} · {t(
          'settings-api',
          { version: `${s.info.api_version}.${s.info.api_minor}` },
        )}
      </p>
      <p class="muted small">
        {t('settings-system', {
          dsm: s.info.system.dsm_version,
          memory: s.info.system.memory_mb,
          cores: s.info.system.cpu_cores,
        })}
      </p>
      <p class="muted small">{t('unofficial')}</p>
    </section>
  {/if}
</div>
