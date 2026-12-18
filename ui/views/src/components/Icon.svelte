<script lang="ts">
  // Line icons of the manager (own drawings).
  let { name, size = 20 }: { name: string; size?: number } = $props();
  const paths: Record<string, string> = {
    overview: 'M4 13h6V4H4zm10 7h6v-9h-6zM4 20h6v-5H4zm10-11h6V4h-6z',
    performance: 'M4 15a8 8 0 1 1 16 0M12 15l4-5M4 19h16',
    database:
      'M12 3c4.4 0 8 1.3 8 3s-3.6 3-8 3-8-1.3-8-3 3.6-3 8-3zm-8 3v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3',
    security: 'M12 3l7 3v5c0 5-3 8.5-7 10-4-1.5-7-5-7-10V6z M9 12l2 2 4-4',
    logs: 'M6 4h9l3 3v13H6z M9 10h6 M9 14h6 M9 18h4',
    after_update: 'M4 12a8 8 0 0 1 14-5l2 2M20 12a8 8 0 0 1-14 5l-2-2M20 5v4h-4M4 19v-4h4',
    expert:
      'M10 4h4l1 3 3 1 2 3-2 3-3 1-1 3h-4l-1-3-3-1-2-3 2-3 3-1z M12 9.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5z',
    install: 'M12 4v11m-5-5 5 5 5-5M5 20h14',
    update: 'M12 20V9m-5 5 5-5 5 5M5 4h14',
    backups: 'M4 12a8 8 0 1 0 3-6.2M4 4v5h5 M12 8v5l3 2',
    move: 'M3 7h11v10H3z M14 10h4l3 3v4h-7 M7 20a1.5 1.5 0 1 0 0-.1 M17 20a1.5 1.5 0 1 0 0-.1',
    diagnostics: 'M4 12h4l2-6 4 12 2-6h4',
    devices: 'M7 3h10v18H7z M11 18h2',
    activity: 'M5 6h14 M5 12h14 M5 18h9',
    settings: 'M4 7h10 M18 7h2 M4 17h4 M12 17h8 M14 5v4 M8 15v4',
    sliders: 'M6 4v16 M12 4v16 M18 4v16 M4 9h4 M10 15h4 M16 7h4',
    check: 'M5 12l5 5 9-10',
    alert: 'M12 4l9 16H3z M12 10v4 M12 17v.5',
    info: 'M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18z M12 11v5 M12 8v.5',
    x: 'M6 6l12 12M18 6 6 18',
    refresh: 'M20 11a8 8 0 0 0-14-4L4 9M4 13a8 8 0 0 0 14 4l2-2 M4 4v5h5 M20 20v-5h-5',
    chevron: 'M9 6l6 6-6 6',
    lock: 'M7 11V8a5 5 0 0 1 10 0v3 M5 11h14v10H5z',
    cloud: 'M7 18a4 4 0 0 1-.5-8 6 6 0 0 1 11.5-1A4.5 4.5 0 0 1 17.5 18z',
    sun: 'M12 8a4 4 0 1 1 0 8 4 4 0 0 1 0-8zM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5 19 19M5 19l1.5-1.5M17.5 6.5 19 5',
    moon: 'M20 14A8 8 0 1 1 10 4a6.5 6.5 0 0 0 10 10z',
  };
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"><path d={paths[name] ?? paths.info} /></svg
>
