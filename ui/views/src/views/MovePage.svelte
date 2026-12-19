<script lang="ts">
  import type { Job, MovePackage, MoveUnfinished } from '../api/types';
  import JobProgress from '../components/JobProgress.svelte';
  import BackupPlan from './BackupPlan.svelte';
  import MoveFetch from './MoveFetch.svelte';
  import MoveInspect from './MoveInspect.svelte';
  import { bytes, date, t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  /** Shortest passphrase of the user's own (as the agent checks it). */
  const MIN_PASSPHRASE = 20;

  const s = useState();
  let list = $state<MovePackage[]>([]);
  let received = $state<MovePackage[]>([]);
  let inspectDir = $state('');
  let job = $state<Job | null>(null);
  let error = $state<string | null>(null);
  let target = $state('');
  let own = $state(false);
  let generated = $state('');
  let ownPass = $state('');
  let ownRepeat = $state('');
  let noted = $state(false);
  let copied = $state(false);
  let finalState = $state(false);
  const moved = $derived(!!s.current?.moved_at);
  const trial = $derived(!!s.current?.trial);
  // Discarding a trial: the installation is gone from the list afterwards.
  let discardJob = $state<Job | null>(null);
  let discardOk = $state(false);
  // Imports that stopped halfway: nothing else shows them.
  let unfinished = $state<MoveUnfinished[]>([]);

  // All-in-One brings its own backup; the helper refuses foreign containers.
  const movable = $derived(s.current?.kind === 'native' || s.current?.kind === 'docker');
  const passphrase = $derived(own ? ownPass : generated);
  const passOk = $derived(
    own
      ? ownPass.length >= MIN_PASSPHRASE && ownPass === ownRepeat && ownPass.trim() === ownPass
      : generated !== '',
  );
  const targetOk = $derived(/^\/volume\d+\/[^@#]/.test(target.trim()));
  const running = $derived(!!job && (job.state === 'running' || job.state === 'queued'));

  async function load() {
    try {
      received = await s.api.moveReceived();
      unfinished = await s.api.moveUnfinished();
      if (s.selected) list = await s.api.movePackages(s.selected);
    } catch (e) {
      error = s.message(e);
    }
  }
  $effect(() => {
    load();
  });

  async function makePassphrase() {
    error = null;
    copied = false;
    noted = false;
    try {
      generated = (await s.api.movePassphrase()).passphrase;
    } catch (e) {
      error = s.message(e);
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(generated);
      copied = true;
    } catch {
      copied = false;
    }
  }

  async function create() {
    if (!s.selected || !passOk || !targetOk || !noted) return;
    if (!(await s.ensureStepUp())) return;
    error = null;
    try {
      if (finalState && !confirm(t('move-final-confirm'))) return;
      job = await s.api.moveExport(s.selected, target.trim(), passphrase, finalState);
      finalState = false;
      // The passphrase stays with the user only.
      generated = '';
      ownPass = '';
      ownRepeat = '';
      noted = false;
    } catch (e) {
      error = s.message(e);
    }
  }

  async function back() {
    if (!s.selected || !confirm(t('move-back-confirm'))) return;
    if (!(await s.ensureStepUp())) return;
    try {
      await s.api.moveBack(s.selected);
      await s.refresh();
    } catch (e) {
      error = s.message(e);
    }
  }

  async function discard() {
    if (!s.selected || !discardOk) return;
    if (!(await s.ensureStepUp())) return;
    error = null;
    try {
      discardJob = await s.api.moveDiscard(s.selected);
      discardOk = false;
    } catch (e) {
      error = s.message(e);
    }
  }

  async function discardHalf(u: MoveUnfinished) {
    if (!confirm(t('move-unfinished-confirm', { path: u.path }))) return;
    if (!(await s.ensureStepUp())) return;
    error = null;
    try {
      discardJob = await s.api.discardUnfinished(u.path);
    } catch (e) {
      error = s.message(e);
    }
  }

  async function discarded() {
    await s.refresh();
    await load();
  }

  async function remove(p: MovePackage) {
    if (!s.selected || !confirm(t('move-delete-confirm'))) return;
    if (!(await s.ensureStepUp())) return;
    try {
      await s.api.deleteMovePackage(s.selected, p.name);
      await load();
    } catch (e) {
      error = s.message(e);
    }
  }
</script>

<div class="stack">
  <h1>{t('move-title')}</h1>
  <p>{t('move-text')}</p>
  {#if trial}
    <section class="card stack">
      <h2>{t('move-trial-title')}</h2>
      <p>{t('move-trial-text')}</p>
      <label class="check"
        ><input type="checkbox" bind:checked={discardOk} />
        {t('move-trial-confirm', { path: s.current?.path ?? '' })}</label
      >
      <div>
        <button
          class="btn"
          onclick={discard}
          disabled={!discardOk || discardJob?.state === 'running'}>{t('move-trial-discard')}</button
        >
      </div>
    </section>
  {/if}
  {#if unfinished.length > 0}
    <section class="card stack">
      <h2>{t('move-unfinished-title')}</h2>
      <p>{t('move-unfinished-text')}</p>
      {#each unfinished as u (u.path)}
        <div class="row spread">
          <code>{u.path}</code>
          <button class="btn" onclick={() => discardHalf(u)}>{t('move-unfinished-discard')}</button>
        </div>
      {/each}
    </section>
  {/if}
  {#if discardJob}
    <section class="card">
      {#key discardJob.id}<JobProgress job={discardJob} ondone={discarded} />{/key}
    </section>
  {/if}
  <section class="card stack">
    <h2>{t('move-contains-title')}</h2>
    <ul>
      <li>{t('move-contains-config')}</li>
      <li>{t('move-contains-web')}</li>
      <li>{t('move-contains-program')}</li>
      <li>{t('move-contains-database')}</li>
      <li>{t('move-contains-inventory')}</li>
    </ul>
    <p class="notice">{t('move-not-data')}</p>
  </section>

  {#if !movable}
    <p class="notice">{t('move-native-only')}</p>
  {:else}
    <section class="card stack">
      {#if moved}
        <div class="notice warn stack">
          <strong>{t('move-moved-title', { date: date(s.current?.moved_at ?? 0) })}</strong>
          <span>{t('move-moved-text')}</span>
          <div><button class="btn" onclick={back}>{t('move-back')}</button></div>
        </div>
      {/if}
      <h2>{t('move-create-title')}</h2>
      <label class="field"
        >{t('move-target')}
        <input type="text" bind:value={target} placeholder="/volume1/backup" spellcheck="false" />
        <span class="muted small">{t('move-target-hint')}</span>
      </label>
      <label class="check"
        ><input type="checkbox" bind:checked={own} onchange={() => (noted = false)} />
        {t('move-own-passphrase')}</label
      >
      {#if own}
        <label class="field"
          >{t('move-passphrase')}<input
            type="password"
            autocomplete="new-password"
            bind:value={ownPass}
          /></label
        >
        <label class="field"
          >{t('move-passphrase-repeat')}<input
            type="password"
            autocomplete="new-password"
            bind:value={ownRepeat}
          /></label
        >
        {#if ownPass && !passOk}<p class="muted small">
            {t('move-passphrase-rule', { min: MIN_PASSPHRASE })}
          </p>{/if}
      {:else}
        <div class="row">
          <button class="btn" onclick={makePassphrase}>{t('move-passphrase-make')}</button>
          {#if generated}<button class="btn" onclick={copy}
              >{copied ? t('move-passphrase-copied') : t('move-passphrase-copy')}</button
            >{/if}
        </div>
        {#if generated}<p><code class="passphrase">{generated}</code></p>{/if}
      {/if}
      <label class="check"
        ><input type="checkbox" bind:checked={finalState} disabled={moved} />
        <span
          ><strong>{t('move-final')}</strong><br /><span class="muted small"
            >{t('move-final-text')}</span
          ></span
        ></label
      >
      <p class="notice warn">{t('move-passphrase-warning')}</p>
      <label class="check"
        ><input type="checkbox" bind:checked={noted} disabled={!passOk} />
        {t('move-passphrase-noted')}</label
      >
      <div>
        <button
          class="btn primary"
          onclick={create}
          disabled={!passOk || !targetOk || !noted || running}>{t('move-create')}</button
        >
      </div>
    </section>
  {/if}

  {#if job}<section class="card"><JobProgress {job} ondone={() => load()} /></section>{/if}
  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}

  <MoveFetch
    onfetched={(dir) => {
      inspectDir = dir;
      load();
    }}
  />

  {#if received.length > 0}
    <section class="card stack">
      <h2>{t('move-received-title')}</h2>
      {#each received as p (p.dir)}
        <div class="row spread">
          <div>
            <code>{p.dir}</code>
            <div class="muted small">
              {bytes(p.size)} · {t('move-nextcloud', { version: p.nextcloud_version })} ·
              {#if p.complete}<span class="badge ok">{t('move-complete')}</span>{:else}<span
                  class="badge critical">{t('move-incomplete')}</span
                >{/if}
            </div>
          </div>
          <button class="btn small" onclick={() => (inspectDir = p.dir)}
            >{t('move-received-check')}</button
          >
        </div>
      {/each}
    </section>
  {/if}

  <MoveInspect bind:dir={inspectDir} />

  {#if movable && !moved}<BackupPlan onmade={() => load()} />{/if}

  <h2>{t('move-list-title')}</h2>
  {#if list.length === 0}<p class="muted">{t('move-empty')}</p>{/if}
  {#each list as p (p.name)}
    <section class="card row spread">
      <div>
        <strong>{date(p.created_at)}</strong>
        <div class="muted small">
          <code>{p.dir}</code><br />
          {#if p.exists}{bytes(p.size)} · {t('move-nextcloud', { version: p.nextcloud_version })} ·
            {p.scheduled ? t('move-kind-scheduled') : t(`move-kind-${p.kind}`)} ·
          {/if}
          {#if !p.exists}<span class="badge warning">{t('move-missing')}</span>
          {:else if p.complete}<span class="badge ok">{t('move-complete')}</span>
          {:else}<span class="badge critical">{t('move-incomplete')}</span>{/if}
        </div>
      </div>
      <button class="btn" onclick={() => remove(p)}>{t('action-delete')}</button>
    </section>
  {/each}
  {#if list.length > 0}<p class="muted small">{t('move-delete-hint')}</p>{/if}
</div>

<style>
  .passphrase {
    font-size: 1.1rem;
    letter-spacing: 0.05em;
    user-select: all;
    word-break: break-all;
  }
</style>
