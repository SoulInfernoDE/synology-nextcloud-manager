<script lang="ts">
  import { untrack } from 'svelte';
  import type { Job } from '../api/types';
  import { t } from '../i18n.svelte';
  import { useState } from '../state.svelte';
  import Icon from './Icon.svelte';

  let {
    job: initial,
    ondone,
    follow = true,
  }: {
    job: Job;
    ondone?: (job: Job) => void;
    /** `false`: the caller follows the job and passes every new state. */
    follow?: boolean;
  } = $props();
  const s = useState();
  let job = $state<Job>(untrack(() => initial));
  let open = $state<Record<number, boolean>>({});
  let error = $state<string | null>(null);

  $effect(() => {
    if (!follow) {
      job = initial;
      return;
    }
    let stopped = false;
    s.api
      .follow(
        untrack(() => initial.id),
        (j) => {
          if (!stopped) job = j;
        },
      )
      .then((j) => {
        if (!stopped) ondone?.(j);
      })
      .catch((e) => (error = s.message(e)));
    return () => (stopped = true);
  });

  async function resume() {
    if (
      ['apply', 'update', 'install', 'restore', 'log-clear'].includes(job.kind) &&
      !(await s.ensureStepUp())
    )
      return;
    try {
      await s.api.resume(job.id);
      job = { ...job, state: 'running' };
      const done = await s.api.follow(job.id, (j) => (job = j));
      ondone?.(done);
    } catch (e) {
      error = s.message(e);
    }
  }
  const icon: Record<string, string> = {
    done: 'check',
    failed: 'x',
    running: 'refresh',
    pending: 'chevron',
    skipped: 'chevron',
  };
</script>

<section class="job" aria-live="polite" aria-busy={job.state === 'running'}>
  <div class="row spread">
    <h3>{t(`job-title-${job.kind}`)}</h3>
    <span
      class="badge {job.state === 'done'
        ? 'ok'
        : job.state === 'failed'
          ? 'critical'
          : job.state === 'paused'
            ? 'warning'
            : 'info'}">{t(`job-state-${job.state}`)}</span
    >
  </div>
  <ol class="steps">
    {#each job.steps as step, i (i)}
      <li class={step.state}>
        <span class="mark"><Icon name={icon[step.state] ?? 'chevron'} size={16} /></span>
        <span class="label"
          >{t(step.key, step.args)}{#if step.args?.target}<span class="muted small">
              · {step.args.target}</span
            >{/if}</span
        >
        {#if step.log}
          <button
            class="btn ghost small"
            aria-expanded={!!open[i]}
            onclick={() => (open[i] = !open[i])}>{t('job-log')}</button
          >
        {/if}
        {#if open[i]}<pre class="log">{step.log}</pre>{/if}
      </li>
    {/each}
  </ol>
  {#if job.error}
    <p class="notice bad">{t(job.error.message, job.error.args)}</p>
  {/if}
  {#if error}<p class="notice bad">{error}</p>{/if}
  {#if job.state === 'paused' || job.state === 'failed'}
    <p class="muted small">{t('job-paused-text')}</p>
    <button class="btn" onclick={resume}>{t('action-resume')}</button>
  {/if}
</section>

<style>
  .steps {
    list-style: none;
    padding: 0;
    margin: 8px 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .steps li {
    display: grid;
    grid-template-columns: 24px 1fr auto;
    align-items: center;
    gap: 8px;
    padding: 4px 0;
  }
  .mark {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--ncm-surface-2);
    color: var(--ncm-muted);
  }
  .done .mark {
    background: var(--ncm-good-soft);
    color: var(--ncm-good);
  }
  .failed .mark {
    background: var(--ncm-bad-soft);
    color: var(--ncm-bad);
  }
  .running .mark {
    background: var(--ncm-accent-soft);
    color: var(--ncm-accent);
  }
  .running .mark :global(svg) {
    animation: spin 1.2s linear infinite;
  }
  .pending .label {
    color: var(--ncm-muted);
  }
  .log {
    grid-column: 2 / 4;
    margin: 4px 0;
    padding: 8px;
    background: var(--ncm-surface-2);
    border-radius: 8px;
    white-space: pre-wrap;
    max-height: 220px;
    overflow: auto;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
