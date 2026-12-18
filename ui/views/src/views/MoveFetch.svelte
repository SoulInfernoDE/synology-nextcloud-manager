<script lang="ts">
  import type { InstanceSummary, Job, MovePackage, MoveSource } from '../api/types';
  import JobProgress from '../components/JobProgress.svelte';
  import { bytes, date, t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  let { onfetched }: { onfetched?: (dir: string) => void } = $props();

  const s = useState();
  let sources = $state<MoveSource[]>([]);
  let pairing = $state('');
  let source = $state<MoveSource | null>(null);
  let instances = $state<InstanceSummary[]>([]);
  let instance = $state('');
  let packages = $state<MovePackage[]>([]);
  let error = $state<string | null>(null);
  let busy = $state(false);
  // A package on the old NAS.
  let remotePassword = $state('');
  let remoteCode = $state('');
  let remoteTarget = $state('');
  let passphrase = $state('');
  let noted = $state(false);
  let remoteJob = $state<Job | null>(null);
  let remoteFinal = $state(false);
  // The copy to this NAS.
  let localTarget = $state('');
  let fetchJob = $state<Job | null>(null);

  const volumeFolder = /^\/volume\d+\/[^@#]/;

  async function load() {
    try {
      sources = await s.api.moveSources();
      if (!source && sources.length > 0) await choose(sources[0]);
    } catch (e) {
      error = s.message(e);
    }
  }
  $effect(() => {
    load();
  });

  async function choose(x: MoveSource) {
    source = x;
    instance = '';
    packages = [];
    error = null;
    try {
      instances = (await s.api.moveSourceInstances(x.id)).filter((i) => i.kind === 'native');
      if (instances.length === 1) await chooseInstance(instances[0].id);
    } catch (e) {
      error = s.message(e);
    }
  }

  async function chooseInstance(id: string) {
    instance = id;
    if (!source || !id) return;
    try {
      packages = await s.api.moveSourcePackages(source.id, id);
    } catch (e) {
      error = s.message(e);
    }
  }

  async function pair() {
    error = null;
    if (!(await s.ensureStepUp())) return;
    busy = true;
    try {
      const added = await s.api.moveSourceAdd(pairing.trim());
      pairing = '';
      sources = await s.api.moveSources();
      await choose(sources.find((x) => x.id === added.id) ?? added);
    } catch (e) {
      error = s.message(e);
    } finally {
      busy = false;
    }
  }

  async function forget(x: MoveSource) {
    if (!confirm(t('move-fetch-forget-confirm'))) return;
    if (!(await s.ensureStepUp())) return;
    try {
      const answer = (await s.api.moveSourceRemove(x.id)) as { revoked?: boolean };
      if (answer?.revoked === false) error = t('move-fetch-not-revoked');
      source = null;
      instances = [];
      packages = [];
      await load();
    } catch (e) {
      error = s.message(e);
    }
  }

  async function makePassphrase() {
    noted = false;
    try {
      passphrase = (await s.api.movePassphrase()).passphrase;
    } catch (e) {
      error = s.message(e);
    }
  }

  async function exportRemote() {
    if (!source || !instance) return;
    error = null;
    busy = true;
    try {
      await s.api.moveSourceStepUp(source.id, remotePassword, remoteCode || null);
      remotePassword = '';
      remoteCode = '';
      if (remoteFinal && !confirm(t('move-final-confirm'))) return;
      remoteJob = await s.api.moveSourceExport(
        source.id,
        instance,
        remoteTarget.trim(),
        passphrase,
        remoteFinal,
      );
      remoteFinal = false;
      passphrase = '';
      noted = false;
      for (;;) {
        await new Promise((r) => setTimeout(r, 2000));
        remoteJob = await s.api.moveSourceJob(source.id, remoteJob.id);
        if (['done', 'failed', 'cancelled', 'paused'].includes(remoteJob.state)) break;
      }
      await chooseInstance(instance);
    } catch (e) {
      error = s.message(e);
    } finally {
      busy = false;
    }
  }

  async function fetch(p: MovePackage) {
    if (!source || !instance || !volumeFolder.test(localTarget.trim())) return;
    error = null;
    if (!(await s.ensureStepUp())) return;
    try {
      fetchJob = await s.api.moveFetch(source.id, instance, p.name, localTarget.trim());
    } catch (e) {
      error = s.message(e);
    }
  }

  function fetched(j: Job) {
    const dir = (j.result as { dir?: string } | null)?.dir;
    if (j.state === 'done' && dir) onfetched?.(dir);
  }
</script>

<section class="card stack">
  <h2>{t('move-fetch-title')}</h2>
  <p class="muted">{t('move-fetch-text')}</p>

  {#if sources.length === 0}
    <label class="field"
      >{t('move-fetch-pairing')}
      <textarea rows="3" bind:value={pairing} spellcheck="false" placeholder={'{"v":1,"url":…}'}
      ></textarea>
      <span class="muted small">{t('move-fetch-pairing-hint')}</span>
    </label>
    <div>
      <button class="btn primary" onclick={pair} disabled={busy || pairing.trim().length < 10}
        >{t('move-fetch-pair')}</button
      >
    </div>
  {:else}
    {#each sources as x (x.id)}
      <div class="row spread">
        <div>
          <strong>{x.host}</strong>
          <span class="muted small"
            >({x.user}) · {t('devices-expires', { date: date(x.expires_at) })}</span
          >
        </div>
        <button class="btn small" onclick={() => forget(x)}>{t('move-fetch-forget')}</button>
      </div>
    {/each}

    {#if instances.length > 1}
      <label class="field"
        >{t('move-fetch-instance')}
        <select
          value={instance}
          onchange={(e) => chooseInstance((e.currentTarget as HTMLSelectElement).value)}
        >
          <option value="">–</option>
          {#each instances as i (i.id)}<option value={i.id}>{i.name} ({i.path})</option>{/each}
        </select>
      </label>
    {:else if instances.length === 0}
      <p class="muted">{t('move-fetch-no-instance')}</p>
    {/if}

    {#if instance}
      <h3>{t('move-fetch-packages')}</h3>
      {#if packages.length === 0}<p class="muted">{t('move-empty')}</p>{/if}
      <label class="field"
        >{t('move-fetch-local-target')}
        <input
          type="text"
          bind:value={localTarget}
          placeholder="/volume1/backup"
          spellcheck="false"
        />
      </label>
      {#each packages as p (p.name)}
        <div class="row spread">
          <div>
            <strong>{date(p.created_at)}</strong>
            <span class="muted small"
              >{bytes(p.size)} · {t('move-nextcloud', { version: p.nextcloud_version })}</span
            >
          </div>
          <button
            class="btn"
            onclick={() => fetch(p)}
            disabled={!p.complete ||
              !volumeFolder.test(localTarget.trim()) ||
              fetchJob?.state === 'running'}>{t('move-fetch-start')}</button
          >
        </div>
      {/each}
      {#if fetchJob}<JobProgress job={fetchJob} ondone={fetched} />{/if}

      <details>
        <summary>{t('move-fetch-remote-title')}</summary>
        <div class="stack">
          <p class="muted small">{t('move-fetch-remote-text')}</p>
          <label class="field"
            >{t('move-fetch-remote-target')}
            <input
              type="text"
              bind:value={remoteTarget}
              placeholder="/volume1/backup"
              spellcheck="false"
            />
          </label>
          <div class="row">
            <button class="btn" onclick={makePassphrase}>{t('move-passphrase-make')}</button>
          </div>
          {#if passphrase}<p><code class="passphrase">{passphrase}</code></p>{/if}
          <label class="check"
            ><input type="checkbox" bind:checked={noted} disabled={!passphrase} />
            {t('move-passphrase-noted')}</label
          >
          <label class="check"
            ><input type="checkbox" bind:checked={remoteFinal} />
            <span
              ><strong>{t('move-final')}</strong><br /><span class="muted small"
                >{t('move-final-text')}</span
              ></span
            ></label
          >
          <label class="field"
            >{t('move-fetch-remote-password')}<input
              type="password"
              autocomplete="off"
              bind:value={remotePassword}
            /></label
          >
          <label class="field"
            >{t('move-fetch-remote-code')}<input
              type="text"
              inputmode="numeric"
              autocomplete="one-time-code"
              bind:value={remoteCode}
            /></label
          >
          <div>
            <button
              class="btn primary"
              onclick={exportRemote}
              disabled={busy ||
                !noted ||
                !remotePassword ||
                !volumeFolder.test(remoteTarget.trim())}>{t('move-create')}</button
            >
          </div>
          {#if remoteJob}
            <p class="muted">
              {t('job-title-move-export')}:
              <span
                class="badge {remoteJob.state === 'done'
                  ? 'ok'
                  : remoteJob.state === 'failed'
                    ? 'critical'
                    : 'info'}">{t(`job-state-${remoteJob.state}`)}</span
              >
            </p>
          {/if}
        </div>
      </details>
    {/if}
  {/if}
  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
</section>

<style>
  .passphrase {
    font-size: 1.05rem;
    user-select: all;
    word-break: break-all;
  }
  textarea {
    font-family: monospace;
  }
</style>
