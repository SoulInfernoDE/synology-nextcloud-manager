<script lang="ts">
  import qrcode from 'qrcode-generator';
  let { text, label }: { text: string; label: string } = $props();
  const svg = $derived.by(() => {
    // A long text (several addresses) needs larger squares more than it
    // needs error correction.
    const qr = qrcode(0, text.length > 300 ? 'L' : 'M');
    qr.addData(text);
    qr.make();
    return qr.createSvgTag({ cellSize: 5, margin: 4, scalable: true });
  });
</script>

<div class="qr" role="img" aria-label={label}>{@html svg}</div>

<style>
  .qr {
    width: 280px;
    max-width: 100%;
    background: #fff;
    border-radius: var(--ncm-radius-s);
    padding: 6px;
  }
</style>
