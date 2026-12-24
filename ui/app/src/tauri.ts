// Transport of the desktop and Android apps: the Rust side (ncm-client)
// signs requests with the device key or uses the DSM session, pins the
// certificate of the NAS and keeps secrets in the system keychain.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { HelperTask, RawResponse, ThisDevice, Transport } from '@ncmanager/views';

export const isTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export class TauriTransport implements Transport {
  readonly kind = 'app' as const;
  readonly version = __APP_VERSION__;
  readonly pairing: ThisDevice;

  constructor(connection: Connection) {
    this.pairing = {
      id: connection.device,
      problem: connection.not_paired,
      name: deviceName,
      async pair(code, name) {
        this.id = (await invoke<Connection>('pair_this_device', { code, name })).device;
        this.problem = null;
      },
      messages: {
        state: () => invoke('message_state'),
        on: () => invoke('messages_on'),
        off: () => invoke('messages_off'),
        test: () => invoke('messages_test'),
      },
    };
  }

  request(method: string, path: string, body?: unknown): Promise<RawResponse> {
    return invoke<RawResponse>('api', { method, path, body: body === undefined ? null : body });
  }

  async bytes(path: string): Promise<Uint8Array> {
    // What is no JSON arrives as base64url text.
    const { body } = await this.request('GET', path);
    if (typeof body !== 'string') throw new Error('no file');
    const text = atob(body.replace(/-/g, '+').replace(/_/g, '/'));
    return Uint8Array.from(text, (c) => c.charCodeAt(0));
  }

  async download(path: string, fileName: string): Promise<void> {
    await invoke('download', { path, fileName });
  }

  async createHelperTask(task: HelperTask, password: string, otp?: string): Promise<void> {
    await invoke('create_helper_task', { task, password, otp: otp ?? null });
  }
}

/** Light or dark of the system changed (Linux; elsewhere the web view knows). */
export const followSystem = (then: (dark: boolean) => void) =>
  void listen<boolean>('system-appearance', (e) => then(e.payload)).catch(() => {});

export interface Connection {
  url: string;
  mode: 'account' | 'device';
  name: string;
  /** Id of this device's pairing. */
  device: string | null;
  /** Signed in, but pairing did not work: why. */
  not_paired: string | null;
}

/** The host name; on Android the model from the web view's own description. */
export async function deviceName(): Promise<string> {
  const host = await invoke<string>('device_name').catch(() => '');
  return (
    host ||
    /Android [^;)]*; ([^;)]+?)(?: Build\/[^;)]*)?[;)]/.exec(navigator.userAgent)?.[1] ||
    'App'
  );
}

export const saved = () => invoke<Connection | null>('saved_connection');
export const connectAccount = (
  url: string,
  user: string,
  password: string,
  otp: string | null,
  pairAs: string | null,
) => invoke<Connection>('connect_account', { url, user, password, otp, pairAs });
/** `url`: where the NAS is, for the short code, which does not say it. */
export const connectPairing = (payload: string, name: string, url: string | null) =>
  invoke<Connection>('connect_pairing', { payload, name, url });
export const disconnect = () => invoke<void>('disconnect');
export const trustCertificate = (url: string, fingerprint: string) =>
  invoke<void>('trust_certificate', { url, fingerprint });
