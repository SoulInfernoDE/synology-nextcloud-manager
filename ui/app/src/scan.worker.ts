// Reads a QR code in a picture of the camera, away from the thread that
// draws the page. Nothing leaves the device.
import jsQR from 'jsqr';

self.onmessage = (e: MessageEvent<{ data: ArrayBuffer; width: number; height: number }>) => {
  const { data, width, height } = e.data;
  const found = jsQR(new Uint8ClampedArray(data), width, height, {
    // The code is dark on light, on the screen as well as on paper.
    inversionAttempts: 'dontInvert',
  });
  self.postMessage(found?.data ?? null);
};
