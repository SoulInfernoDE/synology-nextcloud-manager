/** Phones and tablets scan; a computer shows the code and cannot see it. */
export const canScan = () =>
  /Android/.test(navigator.userAgent) && !!navigator.mediaDevices?.getUserMedia;

/** Whether a scanned text is a pairing code of the manager. */
export function isPairingText(text: string): boolean {
  try {
    const p = JSON.parse(text);
    return typeof p?.url === 'string' && typeof p.code === 'string';
  } catch {
    return false;
  }
}
