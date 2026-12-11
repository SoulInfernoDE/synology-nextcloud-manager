<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '../i18n.svelte';
  import Icon from './Icon.svelte';

  let {
    title,
    onclose,
    children,
    footer,
    wide = false,
  }: {
    title: string;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    wide?: boolean;
  } = $props();

  let box: HTMLDivElement | undefined = $state();
  const previous = document.activeElement as HTMLElement | null;
  const id = `dlg-${Math.random().toString(36).slice(2, 8)}`;

  $effect(() => {
    const first = box?.querySelector<HTMLElement>('input, button, textarea, select, [tabindex]');
    first?.focus();
    return () => previous?.focus();
  });

  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      onclose();
    }
    if (e.key === 'Tab' && box) {
      const items = [
        ...box.querySelectorAll<HTMLElement>(
          'input, button, textarea, select, a[href], [tabindex]:not([tabindex="-1"])',
        ),
      ].filter((x) => !x.hasAttribute('disabled'));
      if (items.length === 0) return;
      const first = items[0];
      const last = items[items.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  }
</script>

<div class="veil" role="presentation" onkeydown={keydown}>
  <div
    class="dialog"
    class:wide
    bind:this={box}
    role="dialog"
    aria-modal="true"
    aria-labelledby={id}
  >
    <header class="row spread">
      <h2 {id}>{title}</h2>
      <button class="btn ghost small" onclick={onclose} aria-label={t('action-close')}
        ><Icon name="x" /></button
      >
    </header>
    <div class="body">{@render children()}</div>
    {#if footer}<footer class="row">{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .veil {
    position: fixed;
    inset: 0;
    background: rgb(10 16 28 / 45%);
    display: grid;
    place-items: center;
    padding: 16px;
    z-index: 50;
  }
  .dialog {
    background: var(--ncm-surface);
    color: var(--ncm-text);
    border-radius: var(--ncm-radius);
    box-shadow: 0 20px 60px rgb(0 0 0 / 30%);
    width: min(520px, 100%);
    max-height: calc(100vh - 32px);
    display: flex;
    flex-direction: column;
  }
  .dialog.wide {
    width: min(860px, 100%);
  }
  header {
    padding: 16px 20px 8px;
  }
  header h2 {
    margin: 0;
  }
  .body {
    padding: 8px 20px 16px;
    overflow: auto;
  }
  footer {
    padding: 12px 20px 16px;
    justify-content: flex-end;
    border-top: 1px solid var(--ncm-border);
  }
</style>
