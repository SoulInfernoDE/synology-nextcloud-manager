<script lang="ts">
  import type { BackupPlanState, Job, MoveKey } from '../api/types';
  import JobProgress from '../components/JobProgress.svelte';
  import { date, t } from '../i18n.svelte';
  import { useState } from '../state.svelte';

  let { onmade }: { onmade?: () => void } = $props();

  const s = useState();
  let current = $state<BackupPlanState | null>(null);
  let error = $state<string | null>(null);
  let saved = $state(false);
  let job = $state<Job | null>(null);

  let enabled = $state(true);
  let target = $state('');
  let recipient = $state('');
  let days = $state(7);
  let hour = $state(3);
  let keep = $state(4);

  // A new key pair; its secret half is shown here only.
  let key = $state<MoveKey | null>(null);
  let noted = $state(false);
  let copied = $state(false);

  const plan = $derived(current?.plan ?? null);
  const ready = $derived(
    /^\/volume\d+\/[^@#]/.test(target.trim()) &&
      /^age1pq1[a-z0-9]{1952}$/.test(recipient.trim()) &&
      (!key || key.recipient !== recipient.trim() || noted),
  );
  const running = $derived(!!job && (job.state === 'running' || job.state === 'queued'));

  async function load(id: string) {
    try {
      const found = await s.api.backupPlan(id);
      if (s.selected !== id) return;
      current = found;
      if (found.plan) {
        enabled = found.plan.enabled;
        target = found.plan.target_dir;
        recipient = found.plan.recipient;
        days = found.plan.every_days;
        hour = found.plan.hour;
        keep = found.plan.keep;
      }
    } catch (e) {
      error = s.message(e);
    }
  }
  $effect(() => {
    if (s.selected) load(s.selected);
  });

  async function makeKey() {
    error = null;
    noted = false;
    copied = false;
    try {
      key = await s.api.moveKey();
      recipient = key.recipient;
    } catch (e) {
      error = s.message(e);
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(key?.secret_key ?? '');
      copied = true;
    } catch {
      copied = false;
    }
  }

  async function save() {
    if (!s.selected || !ready) return;
    if (!(await s.ensureStepUp())) return;
    error = null;
    saved = false;
    try {
      current = await s.api.setBackupPlan(s.selected, {
        enabled,
        target_dir: target.trim(),
        recipient: recipient.trim(),
        every_days: Number(days),
        hour: Number(hour),
        keep: Number(keep),
      });
      key = null;
      noted = false;
      saved = true;
    } catch (e) {
      error = s.message(e);
    }
  }

  async function run() {
    if (!s.selected) return;
    if (!(await s.ensureStepUp())) return;
    error = null;
    try {
      job = await s.api.runBackupPlan(s.selected);
    } catch (e) {
      error = s.message(e);
    }
  }

  async function remove() {
    if (!s.selected || !confirm(t('backup-remove-confirm'))) return;
    if (!(await s.ensureStepUp())) return;
    try {
      await s.api.deleteBackupPlan(s.selected);
      current = null;
      recipient = '';
    } catch (e) {
      error = s.message(e);
    }
  }

  async function done() {
    if (s.selected) await load(s.selected);
    onmade?.();
  }
</script>

<section class="card stack">
  <h2>{t('backup-title')}</h2>
  <p class="muted">{t('backup-text')}</p>
  {#if plan}
    <p class="notice {current?.last_error ? 'bad' : 'good'}" role="status">
      {#if current?.last_error}
        {t('backup-failed', {
          date: date(current.last_try ?? 0),
          reason: t(current.last_error.message, current.last_error.args ?? {}),
        })}
      {:else if current?.last_at}{t('backup-last', { date: date(current.last_at) })}
      {:else}{t('backup-none-yet')}{/if}
    </p>
  {/if}
  <label class="check"><input type="checkbox" bind:checked={enabled} /> {t('backup-enabled')}</label
  >
  <label class="field"
    >{t('backup-target')}
    <input type="text" bind:value={target} placeholder="/volume1/backup" spellcheck="false" />
    <span class="muted small">{t('move-target-hint')}</span>
  </label>
  <div class="row">
    <label class="field"
      >{t('backup-days')}<input type="number" min="1" max="30" bind:value={days} /></label
    >
    <label class="field"
      >{t('backup-hour')}<input type="number" min="0" max="23" bind:value={hour} /></label
    >
    <label class="field"
      >{t('backup-keep')}<input type="number" min="1" max="50" bind:value={keep} /></label
    >
  </div>
  <label class="field"
    >{t('backup-recipient')}
    <textarea rows="3" bind:value={recipient} placeholder="age1pq1…" spellcheck="false"></textarea>
    <span class="muted small">{t('backup-recipient-hint')}</span>
  </label>
  <div class="row">
    <button class="btn" onclick={makeKey}>{t('backup-key-make')}</button>
    {#if key}<button class="btn" onclick={copy}
        >{copied ? t('move-passphrase-copied') : t('backup-key-copy')}</button
      >{/if}
  </div>
  {#if key}
    <p><code class="secret">{key.secret_key}</code></p>
    <p class="notice warn">{t('backup-key-warning')}</p>
    <label class="check"
      ><input type="checkbox" bind:checked={noted} /> {t('backup-key-noted')}</label
    >
  {/if}
  <div class="row">
    <button class="btn primary" onclick={save} disabled={!ready}>{t('backup-save')}</button>
    {#if plan}
      <button class="btn" onclick={run} disabled={running}>{t('backup-run')}</button>
      <button class="btn" onclick={remove}>{t('backup-remove')}</button>
    {/if}
  </div>
  {#if saved}<p class="notice good" role="status">{t('backup-saved')}</p>{/if}
  {#if error}<p class="notice bad" role="alert">{error}</p>{/if}
  {#if job}<JobProgress {job} ondone={done} />{/if}
</section>

<style>
  .secret {
    user-select: all;
    word-break: break-all;
  }
</style>
