// Transport of the DSM window: same origin as DSM, the session cookie and
// the SynoToken of the DSM desktop authenticate every request.

import type { HelperTask } from './types';
import type { RawResponse, Transport } from './client';

interface SynoWindow {
  SYNO?: { SDS?: { Session?: { SynoToken?: string } } };
}

function synoToken(): string {
  try {
    const parent = window.parent as unknown as SynoWindow;
    return parent?.SYNO?.SDS?.Session?.SynoToken ?? '';
  } catch {
    return '';
  }
}

export class DsmTransport implements Transport {
  readonly kind = 'dsm' as const;

  constructor(private readonly base = 'api.cgi') {}

  private headers(json: boolean): Record<string, string> {
    const h: Record<string, string> = { 'x-ncm-client': 'dsm-window' };
    const token = synoToken();
    if (token) h['X-SYNO-TOKEN'] = token;
    if (json) h['Content-Type'] = 'application/json';
    return h;
  }

  async request(method: string, path: string, body?: unknown): Promise<RawResponse> {
    const res = await fetch(`${this.base}${path}`, {
      method,
      credentials: 'same-origin',
      headers: this.headers(body !== undefined),
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    // The gateway always answers 200 and sends the real status in a header.
    const status = Number(res.headers.get('x-ncm-status') ?? res.status);
    const text = await res.text();
    let parsed: unknown = null;
    try {
      parsed = text ? JSON.parse(text) : null;
    } catch {
      parsed = { code: 'generic', message: 'error-generic' };
    }
    return { status, body: parsed };
  }

  async bytes(path: string): Promise<Uint8Array> {
    const res = await fetch(`${this.base}${path}`, {
      credentials: 'same-origin',
      headers: this.headers(false),
    });
    return new Uint8Array(await res.arrayBuffer());
  }

  async download(path: string, fileName: string): Promise<void> {
    const blob = new Blob([(await this.bytes(path)) as BlobPart]);
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = fileName;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 10_000);
  }

  /** DSM's own Web API, with the session of the DSM desktop. */
  private async webapi(params: Record<string, string>): Promise<any> {
    const form = new URLSearchParams(params);
    const res = await fetch('/webapi/entry.cgi', {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded', 'X-SYNO-TOKEN': synoToken() },
      body: form.toString(),
    });
    return res.json();
  }

  /**
   * Creates the boot-triggered root task that runs the helper, as Advanced
   * ACME does: DSM wants the password confirmed for tasks that run as root.
   * A long script is stored with `set` after a short `create`.
   */
  async createHelperTask(task: HelperTask, password: string, otp?: string): Promise<void> {
    const confirm = await this.webapi({
      api: 'SYNO.Core.User.PasswordConfirm',
      method: 'auth',
      version: '2',
      password: JSON.stringify(password),
      ...(otp ? { otp_code: JSON.stringify(otp) } : {}),
    });
    const token = confirm?.data?.SynoConfirmPWToken;
    if (!confirm?.success || !token) throw new Error('step-up-wrong');
    const name = JSON.stringify(task.task_name);
    const common = {
      task_name: name,
      owner: JSON.stringify({ 0: 'root' }),
      event: JSON.stringify('bootup'),
      enable: 'true',
      depend_on_task: JSON.stringify(''),
      notify_enable: 'false',
      notify_mail: JSON.stringify(''),
      notify_if_error: 'false',
      operation_type: JSON.stringify('script'),
      SynoConfirmPWToken: JSON.stringify(token),
    };
    const existing = await this.webapi({
      api: 'SYNO.Core.EventScheduler',
      method: 'get',
      version: '1',
      task_name: name,
    });
    // `get` succeeds without data when the task does not exist.
    const exists = existing?.data?.task_name === task.task_name;
    if (!exists) {
      const created = await this.webapi({
        api: 'SYNO.Core.EventScheduler.Root',
        method: 'create',
        version: '1',
        ...common,
        operation: JSON.stringify('exit 0'),
      });
      if (!created?.success) throw new Error(`helper-create-${created?.error?.code ?? 0}`);
    }
    const set = await this.webapi({
      api: 'SYNO.Core.EventScheduler.Root',
      method: 'set',
      version: '1',
      ...common,
      old_task_name: name,
      operation: JSON.stringify(task.script),
    });
    if (!set?.success) throw new Error(`helper-create-${set?.error?.code ?? 0}`);
    // A running old script ends when asked; then DSM starts the new one.
    if (exists) await this.request('POST', '/api/v1/helper/restart');
    await this.startHelperTask(task.task_name);
  }

  /** Starts the task; DSM ignores `run` while an old instance still ends. */
  async startHelperTask(taskName: string): Promise<void> {
    const name = JSON.stringify(taskName);
    for (let i = 0; i < 12; i++) {
      await this.webapi({
        api: 'SYNO.Core.EventScheduler',
        method: 'run',
        version: '1',
        task_name: name,
      });
      await new Promise((r) => setTimeout(r, 5000));
      const status = await this.request('GET', '/api/v1/helper');
      if ((status.body as { state?: string })?.state === 'ready') return;
    }
  }
}
