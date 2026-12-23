<script lang="ts">
  import type { Finding } from '../api/types';
  import { t } from '../i18n.svelte';
  import GuideBox from './GuideBox.svelte';
  import Icon from './Icon.svelte';
  import LogEntry from './LogEntry.svelte';

  let {
    finding,
    onfix,
    ondone,
  }: {
    finding: Finding;
    onfix?: (id: string) => void;
    /** Marks a log message as done. */
    ondone?: (key: string) => void;
  } = $props();
  const log = $derived(finding.group === 'logs' && finding.args?.sample ? finding.args : null);
  let open = $state(false);
  let guided = $state(false);
  const icon = $derived(
    finding.severity === 'ok' ? 'check' : finding.severity === 'info' ? 'info' : 'alert',
  );
  // A passed check names the good state, not the problem it looked for.
  const title = $derived(finding.severity === 'ok' ? `${finding.title}-ok` : finding.title);
  const why = $derived(`${title}-why`);
</script>

<article class="finding {finding.severity}">
  <div class="mark" aria-hidden="true"><Icon name={icon} /></div>
  <div class="text">
    <div class="row spread">
      <h3>{t(title, finding.args)}</h3>
      <span class="badge {finding.severity}">{t(`severity-${finding.severity}`)}</span>
    </div>
    {#if finding.current || finding.wanted}
      <p class="values small">
        {#if finding.current}<span
            ><span class="muted">{t('current-value')}:</span> <code>{finding.current}</code></span
          >{/if}
        {#if finding.wanted}<span
            ><span class="muted">{t('wanted-value')}:</span> <code>{finding.wanted}</code></span
          >{/if}
      </p>
    {/if}
    {#if log}
      <LogEntry
        entry={{
          kind: log.kind,
          sample: log.sample,
          site: log.site,
          count: Number(log.count),
          day: Number(log.day ?? 0),
          first: Number(log.first ?? 0),
          last: Number(log.last ?? 0),
        }}
      />
    {/if}
    {#if finding.own_choice}<p class="small muted">{t('finding-own-choice')}</p>{/if}
    {#if open}<p class="why">{t(why, finding.args)}</p>{/if}
    {#if finding.guide?.note && !guided}
      <p class="small"><strong>{t('own-problem')}</strong> {t(finding.guide.note)}</p>
    {/if}
    {#if guided && finding.guide}<GuideBox guide={finding.guide} />{/if}
    <div class="row">
      {#if !log}
        <button class="btn ghost small" aria-expanded={open} onclick={() => (open = !open)}
          >{open
            ? t('action-hide')
            : t(finding.severity === 'ok' ? 'finding-checked' : 'finding-why')}</button
        >
      {/if}
      {#if finding.guide}
        <button class="btn small" aria-expanded={guided} onclick={() => (guided = !guided)}
          >{guided ? t('guide-hide') : t('guide-show')}</button
        >
      {/if}
      {#if log?.key && ondone}
        <button class="btn small" onclick={() => ondone(log.key)}>{t('log-done')}</button>
      {/if}
      {#if finding.fixable && onfix}
        <button class="btn small primary" onclick={() => onfix(finding.id)}>
          {#if finding.needs_step_up}<Icon name="lock" size={16} />{/if}
          {finding.own_service ? t('action-incorporate') : t('action-fix')}
        </button>
      {/if}
    </div>
  </div>
</article>

<style>
  .finding {
    display: grid;
    grid-template-columns: 36px 1fr;
    gap: 12px;
    background: var(--ncm-surface);
    border: 1px solid var(--ncm-border);
    border-left: 4px solid var(--ncm-border);
    border-radius: var(--ncm-radius);
    padding: 14px 16px;
  }
  .finding.critical {
    border-left-color: var(--ncm-bad);
  }
  .finding.warning {
    border-left-color: var(--ncm-warn);
  }
  .finding.info {
    border-left-color: var(--ncm-info);
  }
  .finding.ok {
    border-left-color: var(--ncm-good);
  }
  .mark {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    background: var(--ncm-surface-2);
  }
  .critical .mark {
    background: var(--ncm-bad-soft);
    color: var(--ncm-bad);
  }
  .warning .mark {
    background: var(--ncm-warn-soft);
    color: var(--ncm-warn);
  }
  .info .mark {
    background: var(--ncm-info-soft);
    color: var(--ncm-info);
  }
  .ok .mark {
    background: var(--ncm-good-soft);
    color: var(--ncm-good);
  }
  h3 {
    margin: 0;
  }
  .values {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
    margin: 6px 0;
  }
  .values code {
    word-break: break-all;
  }
  .why {
    margin: 6px 0;
  }
  .text {
    min-width: 0;
  }
</style>
