<script lang="ts">
  import { untrack } from 'svelte';
  import type { Profile, SettingsReport, ValidationIssue } from '../api/types';
  import PlanDialog from '../components/PlanDialog.svelte';
  import ProductLogo, { type Product } from '../components/ProductLogo.svelte';
  import { t } from '../i18n.svelte';
  import { GROUPS, id, optional, read, write, type Field } from '../lib/expert';
  import { clone, shown } from '../lib/target';
  import { useState } from '../state.svelte';

  const s = useState();
  let text = $state(JSON.stringify(s.detail?.profile ?? {}, null, 2));
  let issues = $state<ValidationIssue[]>([]);
  let message = $state<string | null>(null);
  let error = $state<string | null>(null);
  let planOpen = $state(false);

  let search = $state('');
  let report = $state<SettingsReport | null>(null);
  const profile = $derived.by((): Profile | null => {
    try {
      return JSON.parse(text);
    } catch {
      return null;
    }
  });
  const now = $derived((s.detail?.observed?.system_config ?? {}) as Record<string, unknown>);
  // Parts found "left as found" when the page opened: the switch stays
  // visible after it was used.
  const left = new Set(
    Object.entries(untrack(() => (s.detail?.profile?.kept ?? {}) as Record<string, unknown>))
      .filter(([, v]) => v === true)
      .map(([k]) => k),
  );
  /** The database in use: MariaDB calls itself MySQL, but not its version. */
  function databaseProduct(): Product {
    const seen = s.detail?.observed?.database;
    const type = String(now.dbtype ?? seen?.kind ?? '');
    if (/^(pgsql|postgres)/.test(type)) return 'postgresql';
    if (/^sqlite/.test(type)) return 'sqlite';
    return seen?.version && !/maria/i.test(seen.version) ? 'mysql' : 'mariadb';
  }
  function product(group: string): Product {
    if (['php', 'fpm', 'opcache'].includes(group)) return 'php';
    if (group === 'redis') return 'redis';
    if (group === 'database') return databaseProduct();
    if (group === 'web') return profile?.runtime?.web_server === 'nginx' ? 'nginx' : 'apache';
    return 'nextcloud';
  }
  const groups = $derived.by(() => {
    const p = profile;
    if (!p) return [];
    const q = search.trim().toLowerCase();
    return GROUPS.filter((g) => !g.when || g.when(p))
      .map((g) => ({
        ...g,
        fields: g.fields.filter(
          (f) =>
            (!f.when || f.when(p)) &&
            (!q || `${t(f.label)} ${f.code} ${t(g.title)}`.toLowerCase().includes(q)),
        ),
      }))
      .filter((g) => g.fields.length);
  });

  $effect(() => {
    untrack(async () => {
      if (!s.selected) return;
      try {
        report = await s.api.settingsReport(s.selected);
      } catch {
        report = null;
      }
    });
  });

  function change(work: (p: Profile) => void) {
    if (!profile) return;
    const p = clone(profile);
    work(p);
    text = JSON.stringify(p, null, 2);
    message = null;
  }
  const set = (f: Field, value: string | null) => change((p) => write(p, f, value));

  /** What an empty field means, with the value in effect if it is known. */
  function standard(f: Field): string {
    const current = f.system ? now[f.system] : undefined;
    const v = current ?? f.standard;
    if (v === undefined || v === null || typeof v === 'object') return '';
    const option = f.options?.find(([o]) => String(o) === String(v));
    return option?.[1] ? t(option[1]) : shown(String(v));
  }

  async function save() {
    if (!s.selected) return;
    error = null;
    message = null;
    if (!profile) {
      error = t('error-invalid');
      return;
    }
    try {
      const v = await s.api.saveProfile(s.selected, profile);
      issues = v.issues;
      if (v.ok) {
        message = t('expert-saved');
        await s.loadDetail();
      }
    } catch (e) {
      error = s.message(e);
    }
  }
</script>

<div class="stack">
  <h1>{t('expert-title')}</h1>
  <p class="muted">{t('expert-text')}</p>
  {#if !s.current?.adopted}
    <p class="notice">{t('expert-not-adopted')}</p>
  {:else}
    <label class="field">{t('expert-search')}<input type="search" bind:value={search} /></label>
    {#if !profile}<p class="notice bad" role="alert">{t('expert-json-broken')}</p>{/if}
    {#each groups as g (g.id)}
      <section class="card stack" aria-labelledby="expert-{g.id}">
        <h2 id="expert-{g.id}" class="titled">
          <ProductLogo product={product(g.id)} />{t(g.title)}
        </h2>
        {#if g.text}<p class="muted">{t(g.text)}</p>{/if}
        {#if g.database && report && !report.database_managed}
          <p class="notice">{t(report.database_own ? 'expert-db-own' : 'settings-db-own')}</p>
        {:else if g.leave && left.has(g.leave)}
          <label class="check notice"
            ><input
              type="checkbox"
              checked={!profile?.kept?.[g.leave]}
              onchange={(e) => {
                const manage = (e.currentTarget as HTMLInputElement).checked;
                change((p) => (p.kept[g.leave!] = !manage));
              }}
            />
            <span><strong>{t(g.leaveLabel!)}</strong> {t('expert-leave-text')}</span></label
          >
        {/if}
        <div class="grid-2">
          {#each g.fields as f (id(f))}
            {@const value = read(profile!, f)}
            <label class="field">
              <span>{t(f.label)}</span>
              {#if f.kind === 'bool' || f.kind === 'choice'}
                <select
                  value={value ?? 'unset'}
                  onchange={(e) => {
                    const v = (e.currentTarget as HTMLSelectElement).value;
                    set(f, v === 'unset' ? null : v);
                  }}
                >
                  {#if optional(f)}<option value="unset"
                      >{standard(f)
                        ? t('expert-unset-now', { value: standard(f) })
                        : t('expert-unset')}</option
                    >{/if}
                  {#if f.kind === 'bool'}
                    <option value="true">{t('yes')}</option>
                    <option value="false">{t('no')}</option>
                  {:else}
                    {#each f.options ?? [] as [o, name] (o)}<option value={String(o)}
                        >{name ? t(name) : o}</option
                      >{/each}
                    {#if value !== null && !f.options?.some(([o]) => String(o) === value)}<option
                        {value}>{value}</option
                      >{/if}
                  {/if}
                </select>
              {:else if f.kind === 'lines'}
                <textarea
                  rows="3"
                  value={value ?? ''}
                  onchange={(e) => set(f, (e.currentTarget as HTMLTextAreaElement).value)}
                ></textarea>
              {:else}
                <input
                  type={f.kind}
                  min={f.min}
                  max={f.max}
                  placeholder={optional(f) ? standard(f) || f.example : f.example}
                  value={value ?? ''}
                  onchange={(e) => set(f, (e.currentTarget as HTMLInputElement).value)}
                />
              {/if}
              <span class="hint"
                ><code>{f.code}</code>{#if f.hint}&ensp;{t(f.hint)}{/if}</span
              >
            </label>
          {/each}
        </div>
      </section>
    {:else}
      {#if profile}<p class="muted">{t('expert-none-found')}</p>{/if}
    {/each}
    <details class="card">
      <summary>{t('expert-raw')}</summary>
      <label class="visually-hidden" for="profile-json">{t('expert-raw')}</label>
      <textarea id="profile-json" rows="24" bind:value={text} spellcheck="false"></textarea>
    </details>
    {#if issues.length}
      <div class="notice warn" role="alert">
        <strong>{t('expert-issues')}</strong>
        <ul>
          {#each issues as i, n (n)}<li>
              <span class="badge {i.severity}">{t(`severity-${i.severity}`)}</span>
              <code>{i.field}</code>: {t(i.message, i.args)}
            </li>{/each}
        </ul>
      </div>
    {/if}
    {#if message}<p class="notice good" role="status">{message}</p>{/if}
    {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
    <div class="row">
      <button class="btn primary" onclick={save}>{t('action-save')}</button>
      <button class="btn" onclick={() => (planOpen = true)}>{t('action-apply-profile')}</button>
    </div>
  {/if}
</div>

{#if planOpen}<PlanDialog findings={['*']} onclose={() => (planOpen = false)} />{/if}

<style>
  .grid-2 {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 12px;
  }
  .titled {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .field {
    min-width: 0;
  }
  .hint code {
    overflow-wrap: anywhere;
  }
  summary {
    cursor: pointer;
    font-weight: 650;
  }
  textarea {
    margin-top: 10px;
  }
</style>
