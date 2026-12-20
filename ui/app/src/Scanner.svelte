<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '@ncmanager/views';
  import { isPairingText } from './scan';

  let { onfound, onclose }: { onfound: (text: string) => void; onclose: () => void } = $props();
  let video = $state<HTMLVideoElement>();
  let problem = $state<string | null>(null);
  let other = $state(false);

  /** Longest side of the picture that is read: a code with several
      addresses has small squares. */
  const SIDE = 1000;

  onMount(() => {
    let stream: MediaStream | undefined;
    let ended = false;
    const worker = new Worker(new URL('./scan.worker.ts', import.meta.url), { type: 'module' });
    const canvas = document.createElement('canvas');
    const context = canvas.getContext('2d', { willReadFrequently: true });

    // The back key of the phone closes the camera, not the app.
    history.pushState({ scanner: true }, '');
    const back = () => onclose();
    addEventListener('popstate', back);
    // The camera does not run on in the background. Android's question for
    // the permission hides the page as well: that is no reason to close.
    const hidden = () => document.hidden && stream && onclose();
    document.addEventListener('visibilitychange', hidden);

    function read() {
      if (ended || !video || !context) return;
      const { videoWidth: w, videoHeight: h } = video;
      if (!w || !h) {
        requestAnimationFrame(read);
        return;
      }
      // The square in the middle, as the page shows it.
      const from = Math.min(w, h);
      const size = Math.min(from, SIDE);
      canvas.width = canvas.height = size;
      context.drawImage(video, (w - from) / 2, (h - from) / 2, from, from, 0, 0, size, size);
      const { data } = context.getImageData(0, 0, size, size);
      worker.postMessage({ data: data.buffer, width: size, height: size }, [data.buffer]);
    }
    worker.onmessage = (e: MessageEvent<string | null>) => {
      if (ended) return;
      if (e.data && isPairingText(e.data)) {
        ended = true;
        navigator.vibrate?.(60);
        onfound(e.data);
        return;
      }
      other = !!e.data || other;
      // One picture after the other, never a queue of them.
      requestAnimationFrame(read);
    };
    worker.onerror = () => (problem = 'connect-scan-failed');

    navigator.mediaDevices
      .getUserMedia({
        audio: false,
        video: {
          facingMode: { ideal: 'environment' },
          width: { ideal: 1920 },
          height: { ideal: 1080 },
        },
      })
      .then(async (s) => {
        stream = s;
        if (ended || !video) {
          s.getTracks().forEach((track) => track.stop());
          return;
        }
        video.srcObject = s;
        await video.play();
        read();
      })
      .catch((e: unknown) => {
        const denied = e instanceof DOMException && e.name === 'NotAllowedError';
        if (!ended) problem = denied ? 'connect-scan-denied' : 'connect-scan-failed';
      });

    return () => {
      ended = true;
      worker.terminate();
      stream?.getTracks().forEach((track) => track.stop());
      document.removeEventListener('visibilitychange', hidden);
      removeEventListener('popstate', back);
      if (history.state?.scanner) history.back();
    };
  });
</script>

<div class="scanner stack">
  {#if problem}
    <p class="notice bad" role="alert">{t(problem)}</p>
  {:else}
    <video bind:this={video} muted playsinline aria-label={t('connect-scan-button')}></video>
    <p class="small" role="status">{other ? t('connect-scan-other') : t('connect-scan-aim')}</p>
  {/if}
  <div><button type="button" class="btn" onclick={onclose}>{t('action-cancel')}</button></div>
</div>

<style>
  video {
    display: block;
    width: 100%;
    aspect-ratio: 1;
    object-fit: cover;
    background: #000;
    border-radius: var(--ncm-radius);
  }
  p {
    margin: 0;
  }
</style>
