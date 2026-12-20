/**
 * Puts text on the clipboard. The clipboard of the browser only exists on
 * encrypted pages; DSM is often opened without encryption at home, where the
 * older way still works.
 */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // Not there or not allowed: the older way.
  }
  const area = document.createElement('textarea');
  area.value = text;
  area.readOnly = true;
  area.style.position = 'fixed';
  area.style.opacity = '0';
  // Inside an open dialog nothing outside can be selected.
  (document.querySelector('dialog[open]') ?? document.body).append(area);
  const before = document.activeElement as HTMLElement | null;
  area.select();
  let done = false;
  try {
    done = document.execCommand('copy');
  } catch {
    // Said by the answer.
  }
  area.remove();
  before?.focus?.();
  return done;
}
