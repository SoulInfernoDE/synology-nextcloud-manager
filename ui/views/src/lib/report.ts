// Reads a diagnostic report (tar.gz) in the browser and puts it in order:
// an overview, sections with plain names, and a search over everything. The
// file never leaves the device, so reports of other people open as well.

export interface ReportFile {
  path: string;
  text: string;
  size: number;
}

/** Sections in the order they are shown. */
export const SECTIONS = [
  'nextcloud',
  'logs',
  'php',
  'database',
  'web',
  'containers',
  'network',
  'dsm',
  'other',
] as const;
export type Section = (typeof SECTIONS)[number];

/** Largest unpacked report: a guard against a crafted file. */
const MAX_BYTES = 100 * 1024 * 1024;

async function gunzip(data: Uint8Array): Promise<Uint8Array> {
  const stream = new Blob([data as BlobPart]).stream().pipeThrough(new DecompressionStream('gzip'));
  const reader = stream.getReader();
  const parts: Uint8Array[] = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > MAX_BYTES) {
      await reader.cancel();
      throw new Error('too large');
    }
    parts.push(value);
  }
  const out = new Uint8Array(size);
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}

/** The regular files of a tar archive (ustar and GNU long names). */
export function untar(data: Uint8Array): ReportFile[] {
  const text = new TextDecoder();
  const field = (at: number, len: number) => {
    const raw = data.subarray(at, at + len);
    const end = raw.indexOf(0);
    return text.decode(end < 0 ? raw : raw.subarray(0, end));
  };
  const files: ReportFile[] = [];
  let long = '';
  for (let at = 0; at + 512 <= data.length;) {
    if (data[at] === 0) break;
    const size = parseInt(field(at + 124, 12).trim() || '0', 8);
    if (!Number.isFinite(size) || size < 0 || at + 512 + size > data.length) throw new Error('tar');
    const type = String.fromCharCode(data[at + 156] || 48);
    const body = data.subarray(at + 512, at + 512 + size);
    if (type === 'L') long = text.decode(body).replace(/\0+$/, '');
    else {
      const prefix = field(at + 257, 5) === 'ustar' ? field(at + 345, 155) : '';
      const name = long || (prefix ? `${prefix}/` : '') + field(at, 100);
      long = '';
      if (type === '0')
        files.push({ path: name.replace(/^\.\//, ''), text: text.decode(body), size });
    }
    at += 512 + Math.ceil(size / 512) * 512;
  }
  return files;
}

export async function readReport(data: Uint8Array): Promise<ReportFile[]> {
  const files = untar(await gunzip(data));
  // Any other archive is no report.
  if (!files.some((f) => f.path.startsWith('dsm/') || f.path.startsWith('nextcloud/')))
    throw new Error('no report');
  return files.sort((a, b) => a.path.localeCompare(b.path));
}

const NETWORK =
  /^dsm(-api)?\/(network|reverse-proxy|ReverseProxy|cert|firewall|ddns|quickconnect|proxy|tls|http-comp|web-dsm|access-control|autoblock|dos-)/;

export function section(path: string): Section {
  const top = path.split('/')[0];
  if (/\/log-[^/]*$/.test(path)) return 'logs';
  if (top === 'nextcloud') return 'nextcloud';
  if (top.startsWith('php') || path === 'dsm/php-binaries' || path === 'dsm/php-fpm-processes')
    return 'php';
  if (['db', 'cache', 'redis', 'mariadb10'].includes(top)) return 'database';
  if (/^(nginx|apache|webstation)/.test(top) || path.startsWith('dsm-api/webstation')) return 'web';
  if (['docker', 'compose', 'mounts'].includes(top) || path.startsWith('dsm-api/docker'))
    return 'containers';
  if (NETWORK.test(path)) return 'network';
  if (top === 'dsm' || top === 'dsm-api') return 'dsm';
  return 'other';
}

/** Files with a plain name of their own (`report-file-<key>`). */
const NAMED: [RegExp, string][] = [
  [/\/occ-status\.json$/, 'status'],
  [/\/occ-setupchecks\.json$/, 'setupchecks'],
  [/\/occ-config-list\.json$/, 'config'],
  [/\/occ-app-list\.json$/, 'apps'],
  [/\/occ-background-mode$/, 'background'],
  [/\/occ-db-size$/, 'db-size'],
  [/\/occ-db-missing-/, 'db-missing'],
  [/\/integrity-core$/, 'integrity'],
  [/\/permissions$/, 'permissions'],
  [/\/log-nextcloud-summary$/, 'log-nextcloud'],
  [/\/log-(apache|nginx|error)[^/]*-summary$/, 'log-web'],
  [/^php-fpm-runtime\//, 'php-running'],
  [/\/php-ini-values$/, 'php-values'],
  [/^db\/.*-variables$/, 'db-variables'],
  [/^db\/.*-status$/, 'db-status'],
  [/^cache\/.*-config$/, 'redis-config'],
  [/^cache\/.*-info$/, 'redis-info'],
  [/^docker\/inspect\//, 'container'],
  [/^docker\/ps$/, 'containers'],
  [/^docker\/images$/, 'images'],
  [/^compose\/.*\.ya?ml$/, 'compose'],
  [/^dsm\/VERSION$/, 'dsm-version'],
  [/^dsm\/hardware$/, 'hardware'],
  [/^dsm\/packages$/, 'packages'],
  [/^dsm\/sysctl-values$/, 'kernel'],
  [/^dsm\/(scheduled-tasks|task-scheduler|synoschedule)/, 'tasks'],
  [/^dsm\/certificate/, 'certificates'],
  [/^dsm(-api)?\/(ReverseProxy|reverse-proxy)/, 'reverse-proxy'],
  [/^dsm-api\/firewall/, 'firewall'],
];
export const fileKey = (path: string): string | null =>
  NAMED.find(([re]) => re.test(path))?.[1] ?? null;

/** Which installation or container a file is about. */
export function owner(path: string): string {
  const p = path.split('/');
  if (p[0] === 'nextcloud') return p[1].replace(/^(native|container)-/, '');
  if (p[0] === 'db' || p[0] === 'cache')
    return p[1].replace(/^container-/, '').replace(/-(variables|status|settings|config|info)$/, '');
  if (p[0] === 'docker' && p[1] === 'inspect') return p[2].replace(/\.json$/, '');
  return '';
}

/** What the report adds to the output of a command that ended with an error. */
const EXIT = /\[exit \d+\]\s*$/;

/** JSON of a file; tools sometimes print a line before it. */
export function json(output: string): unknown {
  const text = output.replace(EXIT, '');
  const start = text.search(/[[{]/);
  if (start < 0 || start > 2000) return undefined;
  const end = Math.max(text.lastIndexOf('}'), text.lastIndexOf(']'));
  try {
    const v = JSON.parse(text.slice(start, end + 1));
    return v !== null && typeof v === 'object' ? v : undefined;
  } catch {
    return undefined;
  }
}

/** Stand-ins the report uses for names, addresses and secrets. */
export const PLACEHOLDER =
  /<REDACTED[^>]*>|REDACTED-TOKEN|\*\*\*REMOVED SENSITIVE VALUE\*\*\*|[\w.-]*\bdomain\d+\.example\b|\buser\d+@example\.invalid\b|\b(?:host|brand)\d+\b|\bnas-host\b|\b(?:192\.0\.2|198\.51\.100|203\.0\.113)\.\d+\b|\b2001:db8:[0-9a-f:]*/gi;

export interface Installation {
  name: string;
  container: boolean;
  version: string;
  php: string;
  maintenance: boolean;
  /** Entries of the last log by level. */
  errors: number | null;
  checks: Check[];
}
export interface Check {
  name: string;
  severity: 'error' | 'warning';
  text: string;
}
export interface Overview {
  dsm: string;
  cores: string;
  memory: number | null;
  processor: string;
  manager: string;
  databases: string[];
  redis: string[];
  installations: Installation[];
  /** Commands that ended with an error, by file. */
  failed: string[];
  /** The report's own check says nothing raw was left. */
  clean: boolean;
}

const line = (text: string, re: RegExp): string => re.exec(text)?.[1]?.trim() ?? '';

function checks(text: string): Check[] {
  const all = json(text) as Record<string, Record<string, Record<string, unknown>>> | undefined;
  if (!all) return [];
  return Object.values(all)
    .flatMap((group) => Object.values(group ?? {}))
    .filter((c) => c && (c.severity === 'error' || c.severity === 'warning'))
    .map((c) => ({
      name: String(c.name ?? ''),
      severity: c.severity as Check['severity'],
      text: String(c.description ?? ''),
    }))
    .sort((a, b) => a.severity.localeCompare(b.severity));
}

export function overview(files: ReportFile[]): Overview {
  const get = (path: string) => files.find((f) => f.path === path)?.text ?? '';
  const version = get('dsm/VERSION');
  const value = (key: string) => line(version, new RegExp(`^${key}="?([^"\\n]*)`, 'm'));
  const update = Number(value('smallfixnumber')) || 0;
  const hardware = get('dsm/hardware');
  const memory = Number(line(hardware, /^Mem:\s+(\d+)/m)) || null;
  const folders = [
    ...new Set(
      files.filter((f) => f.path.startsWith('nextcloud/')).map((f) => f.path.split('/')[1]),
    ),
  ];
  const unique = (list: string[]) => [...new Set(list.filter(Boolean))];
  return {
    dsm: value('productversion')
      ? `${value('productversion')}-${value('buildnumber')}${update ? ` Update ${update}` : ''}`
      : '',
    cores: line(hardware, /^(\d+)\s*$/m),
    memory: memory ? memory * 1024 * 1024 : null,
    processor: line(hardware, /^model name\s*:\s*(.*)$/m),
    manager: line(get('dsm/packages'), /^NCManager-([\d.]+)/m),
    databases: unique(
      files
        .filter((f) => /^db\/.*-variables$/.test(f.path))
        .map((f) => line(f.text, /^(\d[\w.+-]*)/)),
    ),
    redis: unique(
      files
        .filter((f) => /^cache\/.*-info$/.test(f.path))
        .map((f) => line(f.text, /redis_version:(\S+)/)),
    ),
    installations: folders.map((folder) => {
      const at = (name: string) => get(`nextcloud/${folder}/${name}`);
      const status = (json(at('occ-status.json')) ?? {}) as Record<string, unknown>;
      const log = at('log-nextcloud-summary');
      const count = (level: string) =>
        Number(line(log, new RegExp(`^\\s*(\\d+) ${level}\\s*$`, 'm')));
      return {
        name: folder.replace(/^(native|container)-/, ''),
        container: folder.startsWith('container-'),
        version: String(status.versionstring ?? ''),
        php: line(at('php-binary') + at('php-version'), /PHP (\d+\.\d+\.\d+)/),
        maintenance: status.maintenance === true,
        errors: log ? count('ERROR') + count('FATAL') : null,
        checks: checks(at('occ-setupchecks.json')),
      };
    }),
    // A command that answered in full only says that something is not right
    // (`occ setupchecks` with warnings).
    failed: files.filter((f) => EXIT.test(f.text) && json(f.text) === undefined).map((f) => f.path),
    clean: /verification hits: 0\b/.test(get('_SUMMARY.txt')),
  };
}

export interface Hit {
  path: string;
  line: number;
  text: string;
}
/** Lines that hold `query`, and the names of files that do. */
export function search(files: ReportFile[], query: string, limit = 200): Hit[] {
  const q = query.trim().toLowerCase();
  const hits: Hit[] = [];
  if (q.length < 2) return hits;
  for (const f of files) {
    if (f.path.toLowerCase().includes(q)) hits.push({ path: f.path, line: 0, text: '' });
    if (f.text.toLowerCase().includes(q))
      for (const [i, l] of f.text.split('\n').entries()) {
        const at = l.toLowerCase().indexOf(q);
        if (at < 0) continue;
        const from = Math.max(0, at - 60);
        hits.push({
          path: f.path,
          line: i + 1,
          text: (from ? '…' : '') + l.slice(from, at + q.length + 100).trim(),
        });
        if (hits.length >= limit) return hits;
      }
    if (hits.length >= limit) return hits;
  }
  return hits;
}
