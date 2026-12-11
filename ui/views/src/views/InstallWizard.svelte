<script lang="ts">
  import type { Job, TemplateInfo, ValidationIssue } from '../api/types';
  import JobProgress from '../components/JobProgress.svelte';
  import { t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  const s = useState();
  const steps = ['way', 'address', 'storage', 'template', 'account', 'summary'] as const;
  let index = $state(0);
  let templates = $state<TemplateInfo[]>([]);
  let template = $state('recommended');
  let kind = $state<'native' | 'docker'>('native');
  let web = $state<'apache' | 'nginx'>('apache');
  let hostname = $state('');
  let webroot = $state('/volume1/web/nextcloud');
  let data = $state('/volume1/nextcloud-data');
  let project = $state('/volume1/docker/nextcloud-db');
  let backups = $state('/volume1/docker/nextcloud-db/backups');
  let adminUser = $state('admin');
  let adminPassword = $state('');
  let adminEmail = $state('');
  let issues = $state<ValidationIssue[]>([]);
  let error = $state<string | null>(null);
  let job = $state<Job | null>(null);
  let busy = $state(false);

  $effect(() => {
    s.api
      .templates()
      .then((list) => (templates = list))
      .catch((e) => (error = s.message(e)));
  });

  function profile() {
    const base = structuredClone(templates.find((x) => x.id === template)?.profile ?? {});
    base.hostname = hostname.trim();
    base.runtime = { ...base.runtime, kind, web_server: web };
    if (kind === 'docker') {
      webroot = `${project}/html`;
    }
    base.paths = {
      ...base.paths,
      webroot,
      data,
      project,
      backups,
      database: `${project}/mariadb`,
      sockets: `${project}/sockets`,
    };
    base.nextcloud = { ...base.nextcloud, trusted_domains: [hostname.trim()] };
    return base;
  }

  async function next() {
    error = null;
    if (steps[index] === 'template' || steps[index] === 'storage' || steps[index] === 'address') {
      try {
        const v = await s.api.validate(profile());
        issues = v.issues.filter((i) => i.severity === 'critical');
        if (!v.ok) return;
      } catch (e) {
        error = s.message(e);
        return;
      }
    }
    if (steps[index] === 'address' && !hostname.trim()) {
      error = t('error-hostname-missing');
      return;
    }
    index = Math.min(index + 1, steps.length - 1);
  }

  async function start() {
    if (!(await s.ensureStepUp())) return;
    busy = true;
    error = null;
    try {
      job = await s.api.install({
        profile: profile(),
        admin_user: adminUser,
        admin_password: adminPassword,
        admin_email: adminEmail || null,
      });
      adminPassword = '';
    } catch (e) {
      error = s.message(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="stack">
  <h1>{t('install-title')}</h1>
  {#if job}
    <section class="card"><JobProgress {job} ondone={() => s.refresh()} /></section>
  {:else}
    <ol class="progress" aria-label={t('install-title')}>
      {#each steps as step, i (step)}
        <li
          class:current={i === index}
          class:done={i < index}
          aria-current={i === index ? 'step' : undefined}
        >
          {t(`install-step-${step}`)}
        </li>
      {/each}
    </ol>
    <section class="card stack">
      {#if steps[index] === 'way'}
        <fieldset class="stack">
          <legend class="visually-hidden">{t('install-step-way')}</legend>
          <label class="choice"
            ><input type="radio" bind:group={kind} value="native" /><span
              ><strong>{t('install-way-native')}</strong><span class="muted small"
                >{t('install-way-native-text')}</span
              ></span
            ></label
          >
          <label class="choice"
            ><input type="radio" bind:group={kind} value="docker" /><span
              ><strong>{t('install-way-docker')}</strong><span class="muted small"
                >{t('install-way-docker-text')}</span
              ></span
            ></label
          >
        </fieldset>
        {#if kind === 'native'}
          <fieldset class="stack">
            <legend>{t('install-web-server')}</legend>
            <label class="choice"
              ><input type="radio" bind:group={web} value="apache" /><span
                >{t('install-web-apache')}</span
              ></label
            >
            <label class="choice"
              ><input type="radio" bind:group={web} value="nginx" /><span
                >{t('install-web-nginx')}</span
              ></label
            >
          </fieldset>
        {/if}
      {:else if steps[index] === 'address'}
        <label class="field"
          >{t('install-hostname')}<input
            type="text"
            bind:value={hostname}
            placeholder="cloud.example.com"
            autocomplete="off"
            aria-invalid={error !== null && !hostname.trim()}
          /><span class="hint">{t('install-hostname-hint')}</span></label
        >
      {:else if steps[index] === 'storage'}
        {#if kind === 'native'}<label class="field"
            >{t('install-webroot')}<input type="text" bind:value={webroot} /></label
          >{/if}
        <label class="field"
          >{t('install-data')}<input type="text" bind:value={data} /><span class="hint"
            >{t('install-data-hint')}</span
          ></label
        >
        <label class="field">{t('install-project')}<input type="text" bind:value={project} /></label
        >
        <label class="field">{t('install-backups')}<input type="text" bind:value={backups} /></label
        >
      {:else if steps[index] === 'template'}
        <fieldset class="stack">
          <legend>{t('install-template')}</legend>
          {#each templates as tpl (tpl.id)}
            <label class="choice"
              ><input type="radio" bind:group={template} value={tpl.id} /><span
                ><strong>{t(tpl.title)}</strong><span class="muted small">{t(tpl.description)}</span
                ></span
              ></label
            >
          {/each}
          <p class="muted small">{t('install-template-hint')}</p>
        </fieldset>
      {:else if steps[index] === 'account'}
        <h2>{t('install-admin')}</h2>
        <label class="field"
          >{t('install-admin-user')}<input
            type="text"
            bind:value={adminUser}
            autocomplete="username"
          /></label
        >
        <label class="field"
          >{t('install-admin-password')}<input
            type="password"
            bind:value={adminPassword}
            autocomplete="new-password"
            minlength="10"
            aria-invalid={adminPassword.length > 0 && adminPassword.length < 10}
          /><span class="hint">{t('install-admin-password-hint')}</span></label
        >
        <label class="field"
          >{t('install-admin-email')}<input
            type="email"
            bind:value={adminEmail}
            autocomplete="email"
          /></label
        >
      {:else}
        <p>{t('install-summary-text')}</p>
        <dl class="summary">
          <dt>{t('install-step-way')}</dt>
          <dd>{kind === 'native' ? t('install-way-native') : t('install-way-docker')}</dd>
          <dt>{t('install-hostname')}</dt>
          <dd><code>{hostname}</code></dd>
          <dt>{t('install-data')}</dt>
          <dd><code>{data}</code></dd>
          <dt>{t('install-template')}</dt>
          <dd>{t(templates.find((x) => x.id === template)?.title ?? template)}</dd>
          <dt>{t('install-admin-user')}</dt>
          <dd><code>{adminUser}</code></dd>
        </dl>
      {/if}

      {#if issues.length}
        <div class="notice bad" role="alert">
          <ul>
            {#each issues as i (i.field + i.message)}<li>
                <code>{i.field}</code>: {t(i.message, i.args)}
              </li>{/each}
          </ul>
        </div>
      {/if}
      {#if error}<p class="notice bad" role="alert">{error}</p>{/if}

      <div class="row spread">
        <button class="btn" disabled={index === 0} onclick={() => (index -= 1)}
          >{t('action-back')}</button
        >
        {#if index < steps.length - 1}
          <button
            class="btn primary"
            onclick={next}
            disabled={steps[index] === 'account' && (adminPassword.length < 10 || !adminUser)}
            >{t('action-next')}</button
          >
        {:else}
          <button class="btn primary" onclick={start} disabled={busy}>{t('install-start')}</button>
        {/if}
      </div>
    </section>
  {/if}
</div>

<style>
  .progress {
    list-style: none;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 0;
    margin: 0;
  }
  .progress li {
    padding: 4px 12px;
    border-radius: 999px;
    background: var(--ncm-surface-2);
    color: var(--ncm-muted);
    font-size: 0.88rem;
  }
  .progress li.done {
    background: var(--ncm-good-soft);
    color: var(--ncm-good);
  }
  .progress li.current {
    background: var(--ncm-accent);
    color: var(--ncm-accent-text);
    font-weight: 650;
  }
  fieldset {
    border: 0;
    padding: 0;
    margin: 0;
  }
  legend {
    font-weight: 650;
    margin-bottom: 6px;
  }
  .choice {
    display: grid;
    grid-template-columns: 22px 1fr;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--ncm-border);
    border-radius: var(--ncm-radius-s);
    cursor: pointer;
  }
  .choice span {
    display: flex;
    flex-direction: column;
  }
  .choice:has(input:checked) {
    border-color: var(--ncm-accent);
    background: var(--ncm-accent-soft);
  }
  .summary {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 16px;
  }
  .summary dt {
    color: var(--ncm-muted);
  }
  .summary dd {
    margin: 0;
  }
</style>
