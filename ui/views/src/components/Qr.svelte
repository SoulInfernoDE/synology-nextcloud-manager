<script lang="ts">
  import qrcode from 'qrcode-generator';
  let { text, label }: { text: string; label: string } = $props();
  const svg = $derived.by(() => {
    const qr = qrcode(0, 'M');
    qr.addData(text);
    qr.make();
    return qr.createSvgTag({ cellSize: 5, margin: 4, scalable: true });
  });
</script>

<div class="qr" role="img" aria-label={label}>{@html svg}</div>

<style>
  .qr {
    width: 240px;
    max-width: 100%;
    background: #fff;
    border-radius: var(--ncm-radius-s);
    padding: 6px;
  }
</style>
