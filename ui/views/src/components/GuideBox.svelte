<script lang="ts">
  import type { Guide } from '../api/types';
  import { t } from '../i18n.svelte';
  import { useState, type Page } from '../state.svelte';

  // What to do where the manager changes nothing itself: a text, lines to
  // copy, and the page of the app that helps.

  let { guide }: { guide: Guide } = $props();
  const s = useState();
  let copied = $state(-1);

  async function copy(text: string, i: number) {
    try {
      await navigator.clipboard.writeText(text);
      copied = i;
      setTimeout(() => (copied = -1), 2000);
    } catch {
      copied = -1;
    }
  }
</script>

<div class="guide stack small">
  <p>{t(guide.text, guide.args)}</p>
  {#if guide.note}<p><strong>{t('own-problem')}</strong> {t(guide.note)}</p>{/if}
  {#each guide.snippets ?? [] as x, i (i)}
    <div>
      <div class="row spread">
        <span class="muted">{t(x.title)}</span>
        <button type="button" class="btn ghost small" onclick={() => copy(x.text, i)}
          >{copied === i ? t('settings-db-copied') : t('action-copy')}</button
        >
      </div>
      <pre>{x.text}</pre>
    </div>
  {/each}
  {#if guide.page}
    <div>
      <button type="button" class="btn small" onclick={() => (s.page = guide.page as Page)}
        >{t(`guide-open-${guide.page.replace(/_/g, '-')}`)}</button
      >
    </div>
  {/if}
</div>

<style>
  .guide {
    border-left: 3px solid var(--ncm-info);
    padding: 4px 0 4px 12px;
    margin: 8px 0;
    gap: 8px;
  }
  p {
    margin: 0;
  }
  pre {
    margin: 4px 0 0;
    padding: 8px 10px;
    background: var(--ncm-surface-2);
    border-radius: var(--ncm-radius-s);
    white-space: pre-wrap;
    word-break: break-word;
  }
</style>
