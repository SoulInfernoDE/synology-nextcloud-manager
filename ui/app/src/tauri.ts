// Transport of the desktop and Android apps: the Rust side (ncm-client)
// signs requests with the device key or uses the DSM session, pins the
// certificate of the NAS and keeps secrets in the system keychain.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { HelperTask, RawResponse, Transport } from '@ncmanager/views';

export const isTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export class TauriTransport implements Transport {
  readonly kind = 'app' as const;

  request(method: string, path: string, body?: unknown): Promise<RawResponse> {
    return invoke<RawResponse>('api', { method, path, body: body === undefined ? null : body });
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
}

export const saved = () => invoke<Connection | null>('saved_connection');
export const connectAccount = (url: string, user: string, password: string, otp: string | null) =>
  invoke<Connection>('connect_account', { url, user, password, otp });
export const connectPairing = (payload: string, name: string) =>
  invoke<Connection>('connect_pairing', { payload, name });
export const disconnect = () => invoke<void>('disconnect');
export const trustCertificate = (url: string, fingerprint: string) =>
  invoke<void>('trust_certificate', { url, fingerprint });
