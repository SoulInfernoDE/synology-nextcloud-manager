// Sample data for the browser preview and screenshots. Nothing is sent
// anywhere; all names are examples.

import type { RawResponse, Transport } from './client';
import type * as T from './types';

const now = () => Math.floor(Date.now() / 1000);

function finding(
  id: string,
  group: T.Group,
  severity: T.Severity,
  extra: Partial<T.Finding> = {},
): T.Finding {
  return {
    id,
    group,
    severity,
    title: `finding-${id.replace(/[._]/g, '-')}`,
    current: null,
    wanted: null,
    fixable: severity !== 'ok',
    needs_step_up: false,
    ...extra,
  };
}

const FINDINGS: T.Finding[] = [
  finding('upd.cron_task', 'after_update', 'critical'),
  finding('sec.open_basedir_typo', 'security', 'critical', {
    current: '/tmp/var/services/web',
    args: { parts: '/tmp/var/services/web' },
  }),
  finding('perf.cli_extensions', 'performance', 'critical', { args: { missing: 'apcu, redis' } }),
  finding('perf.php_memory', 'performance', 'warning', { current: '128M', wanted: '1G' }),
  finding('perf.output_buffering', 'performance', 'warning', { current: '4096', wanted: 'off' }),
  finding('perf.opcache_interned', 'performance', 'warning', { current: '8', wanted: '32' }),
  finding('sec.https', 'security', 'warning', { wanted: 'https' }),
  finding('upd.background_mode', 'after_update', 'warning', { current: 'ajax', wanted: 'cron' }),
  finding('upd.eadir', 'after_update', 'warning', {
    current: '2',
    wanted: '0',
    args: { count: '2' },
  }),
  finding('db.buffer_pool', 'database', 'info', { current: '128M', wanted: '1G' }),
  finding('perf.apache_workers', 'performance', 'info', { current: '150 → 128', wanted: '128' }),
  finding('sec.permissions', 'security', 'info', {
    current: 'http:http 755',
    wanted: 'root:http 750',
    needs_step_up: true,
    args: { count: '31840' },
  }),
  finding('logs.harmless', 'logs', 'info', {
    current: '412',
    fixable: true,
    args: {
      source: 'apache',
      kind: 'favicon-missing',
      sample: 'AH00128: File does not exist: /volume1/<path>',
    },
  }),
  // Two messages that differ only after the part that is shown.
  ...['14', '6'].map((count) =>
    finding('logs.errors', 'logs', 'info', {
      current: count,
      fixable: false,
      args: {
        source: 'nextcloud',
        count,
        day: '2',
        key: `demo-${count}`,
        first: String(now() - 5 * 86400),
        last: String(now() - 7200),
        sample:
          'Exception: The requested uri cannot be processed by the app for the account <user>…',
      },
      guide: { text: 'guide-logs-errors', args: { sample: 'Exception: The requested uri …' } },
    }),
  ),
  finding('perf.redis_unlimited', 'performance', 'info', {
    current: '0',
    wanted: '512mb',
    fixable: true,
    needs_step_up: true,
    own_service: 'cache',
    guide: {
      text: 'guide-redis-own',
      snippets: [
        { title: 'guide-in-redis-conf', text: 'maxmemory 512mb\nmaxmemory-policy noeviction' },
        {
          title: 'guide-in-compose',
          text: '--maxmemory 512mb --maxmemory-policy noeviction',
        },
      ],
    },
  }),
  finding('db.slow_log_noise', 'database', 'warning', {
    current: 'ON',
    wanted: 'OFF',
    fixable: true,
    needs_step_up: true,
    own_service: 'db',
    guide: {
      text: 'guide-database-own',
      snippets: [{ title: 'guide-in-mysqld', text: 'log_queries_not_using_indexes = 0' }],
    },
  }),
  finding('db.missing_indices', 'database', 'ok'),
  finding('sec.redis_password', 'security', 'ok'),
  finding('sec.trusted_domains', 'security', 'ok'),
  finding('perf.memcache_local', 'performance', 'ok'),
  finding('logs.loglevel', 'logs', 'ok'),
];

function counts(list: T.Finding[]): T.FindingCounts {
  const c = { critical: 0, warning: 0, info: 0, ok: 0 };
  for (const f of list) c[f.severity]++;
  return c;
}

/** Entries over some days, the newest first. */
function demoLog(): T.LogLine[] {
  const kinds: [string, string, string][] = [
    ['error', 'files', 'OCP\\Files\\NotFoundException: /<user>/files/Notes'],
    ['warning', 'core', "Login failed: '<user>' (Remote IP: <ip>)"],
    ['warning', 'PHP', 'Undefined array key "size" at apps/photos/lib/Album.php#88'],
    ['info', 'updater', 'Checked for updates'],
    ['error', 'webdav', 'Sabre\\DAV\\Exception\\Locked: The file is locked'],
  ];
  return Array.from({ length: 230 }, (_, i) => {
    const [level, app, message] = kinds[i % kinds.length];
    return {
      time: now() - 600 - i * 2900,
      level,
      app,
      message,
      details: [
        { name: 'user', value: '<user>' },
        { name: 'address', value: '<ip>' },
        { name: 'request', value: 'GET /remote.php/dav/files/…' },
        ...(level === 'error'
          ? [
              { name: 'place', value: 'lib/private/Files/View.php:1180' },
              {
                name: 'trace',
                value:
                  'apps/dav/lib/Connector/Sabre/File.php:214 OC\\Files\\View->fopen\n3rdparty/sabre/dav/lib/DAV/Server.php:1098 OCA\\DAV\\Connector\\Sabre\\File->get',
              },
            ]
          : []),
        { name: 'version', value: '35.0.4' },
      ],
    };
  });
}

export class DemoTransport implements Transport {
  readonly kind = 'demo' as const;
  private findings = [...FINDINGS];
  private adoptedDocker = false;
  private synocommunity = false;
  private jobs = new Map<string, { job: T.Job; started: number }>();
  private stepUpUntil = 0;
  private settings: T.Settings = {
    remote_access: false,
    drift_check_hours: 6,
    device_lifetime_days: 90,
  };
  private devices: T.Device[] = [
    {
      id: 'dev1',
      name: 'Phone',
      user: 'admin',
      created_at: now() - 86400 * 12,
      last_used: now() - 3600,
      expires_at: now() + 86400 * 78,
    },
  ];

  private summaries(): T.InstanceSummary[] {
    const c = counts(this.findings);
    return [
      {
        id: 'a1b2c3d4e5f6',
        kind: 'native',
        name: 'cloud',
        path: '/volume1/web/nextcloud',
        version: '35.0.3',
        maintenance: false,
        adopted: true,
        health: c.critical ? 'problem' : c.warning ? 'attention' : 'good',
        counts: c,
        checked_at: now() - 240,
      },
      {
        id: 'f6e5d4c3b2a1',
        kind: 'docker',
        name: 'nextcloud-app',
        path: '/volume1/docker/nextcloud',
        version: '35.0.3',
        maintenance: false,
        adopted: this.adoptedDocker,
        health: 'good',
        counts: { critical: 0, warning: 0, info: 1, ok: 14 },
        checked_at: now() - 240,
      },
    ];
  }

  private profile(): T.Profile {
    return {
      template: 'recommended',
      runtime: {
        kind: 'native',
        web_server: 'apache',
        php_version: '8.4',
        php_profile: 'Nextcloud',
        image: 'nextcloud:35-apache',
      },
      hostname: 'cloud.example.com',
      paths: {
        webroot: '/volume1/web/nextcloud',
        data: '/volume1/nextcloud-data',
        database: '/volume1/docker/nextcloud-db/mariadb',
        sockets: '/volume1/docker/nextcloud-db/sockets',
        log_file: '',
        temp: '',
        backups: '/volume1/docker/nextcloud-db/backups',
        project: '/volume1/docker/nextcloud-db',
      },
      php: {
        memory_limit: '1G',
        upload_max_filesize: '16G',
        post_max_size: '16G',
        max_execution_time: 3600,
        max_input_time: 3600,
        default_socket_timeout: 3600,
        output_buffering: 'off',
        opcache_memory_mb: 256,
        opcache_interned_strings_mb: 32,
        opcache_enable_cli: true,
        apcu_shm_size: '128M',
        apcu_enable_cli: true,
        sessions_in_redis: true,
        timezone: 'Europe/Berlin',
        fpm: {
          mode: 'dynamic',
          max_children: 40,
          start_servers: 8,
          min_spare_servers: 4,
          max_spare_servers: 16,
        },
        cli_memory_limit: '1G',
        extensions: [
          'bcmath',
          'curl',
          'exif',
          'gd',
          'gmp',
          'imagick',
          'intl',
          'mysqli',
          'pdo_mysql',
          'redis',
          'sodium',
          'zip',
        ],
        extra_open_basedir: [],
      },
      database: {
        kind: 'mariadb_container',
        image: 'mariadb:11.8',
        buffer_pool_size: '1G',
        max_connections: 300,
        transaction_isolation: 'READ-COMMITTED',
      },
      cache: {
        kind: 'redis_container',
        image: 'redis:8',
        maxmemory: '512mb',
        maxmemory_policy: 'noeviction',
      },
      nextcloud: { default_phone_region: 'DE', loglevel: 2, maintenance_window_start: 1 },
    };
  }

  private info(): T.Info {
    return {
      version: '0.1.0',
      api_version: 1,
      api_minor: 1,
      helper: { state: 'ready', version: '0.1.0', last_seen: now() },
      session: {
        user: 'admin',
        mode: 'dsm_session',
        step_up_until: this.stepUpUntil,
        language: 'en',
      },
      settings: this.settings,
      system: {
        dsm_version: '7.3.2-86009',
        model: 'DS920+',
        arch: 'x86_64',
        memory_mb: 8192,
        cpu_cores: 4,
        timezone: 'Europe/Berlin',
        php_versions: ['8.2', '8.4'],
        web_station: true,
        container_manager: true,
        apache24: true,
        interfaces: ['ovs_eth0'],
        volumes: [
          {
            path: '/volume1',
            filesystem: 'btrfs',
            free_bytes: 2.1e12,
            total_bytes: 3.8e12,
            ssd: false,
          },
          {
            path: '/volume4',
            filesystem: 'btrfs',
            free_bytes: 4.2e11,
            total_bytes: 4.8e11,
            ssd: true,
          },
        ],
      },
    };
  }

  private startJob(kind: string, steps: string[], instance: string | null = null): T.Job {
    const job: T.Job = {
      id: `${kind}-${now()}-${Math.random().toString(36).slice(2, 7)}`,
      kind,
      instance,
      state: 'running',
      created_at: now(),
      updated_at: now(),
      user: 'admin',
      steps: steps.map((key) => ({ key, state: 'pending', log: '' })),
      error: null,
      result: null,
    };
    this.jobs.set(job.id, { job, started: Date.now() });
    return job;
  }

  private logCopies: Record<string, T.LogLine[]> = {};
  private logLines: T.LogLine[] = demoLog();

  private logs(what: string, body: unknown): RawResponse {
    const ok = (b: unknown): RawResponse => ({ status: 200, body: b });
    const file = (id: string, kind: T.LogFile['kind'], lines: number): T.LogFile => ({
      id,
      kind,
      size: lines * 1180,
      modified: now() - 60,
    });
    if (what === 'files')
      return ok({
        files: [
          file('nextcloud', 'nextcloud', this.logLines.length),
          ...Object.entries(this.logCopies).map(([n, l]) => file(`copy:${n}`, 'copy', l.length)),
        ],
        problem: '',
      });
    if (what === 'read') {
      const r = body as T.LogReadRequest;
      const lines =
        r.file === 'nextcloud' ? this.logLines : (this.logCopies[r.file.slice(5)] ?? []);
      const rank = ['debug', 'info', 'warning', 'error', 'fatal'];
      const q = (r.search ?? '').toLowerCase();
      const hits = lines
        .filter((l) => rank.indexOf(l.level) >= (r.level ?? 0))
        .filter((l) => `${l.app} ${l.message}`.toLowerCase().includes(q));
      const from = r.before ? hits.length - r.before : 0;
      const left = hits.length - from - 100;
      return ok({ entries: hits.slice(from, from + 100), next: left > 0 ? left : null });
    }
    if (what === 'clear') {
      if ((body as { backup: boolean }).backup)
        this.logCopies[`nextcloud.log-${now()}.gz`] = this.logLines;
      this.logLines = [];
      return ok(this.startJob('log-clear', ['step-log-clear', 'step-check'], 'demo'));
    }
    delete this.logCopies[decodeURIComponent(what.replace('copies/', ''))];
    return ok({ removed: true });
  }

  private progress(id: string): T.Job | undefined {
    const entry = this.jobs.get(id);
    if (!entry) return undefined;
    const done = Math.floor((Date.now() - entry.started) / 700);
    const job = entry.job;
    job.steps = job.steps.map((s, i) => ({
      ...s,
      state: i < done ? 'done' : i === done ? 'running' : 'pending',
      log: i < done ? 'ok' : '',
    }));
    if (done >= job.steps.length) {
      job.state = 'done';
      if (job.kind === 'move-inspect')
        job.result = demoInspection() as unknown as Record<string, unknown>;
      if (job.kind === 'move-fetch') job.result = { dir: '/volume1/backup/ncm-move-1766000000' };
      if (job.kind === 'apply')
        this.findings = this.findings.map((f) => ({
          ...f,
          severity: 'ok' as T.Severity,
          fixable: false,
        }));
    }
    return job;
  }

  async request(method: string, path: string, body?: unknown): Promise<RawResponse> {
    await new Promise((r) => setTimeout(r, 120));
    const ok = (b: unknown): RawResponse => ({ status: 200, body: b });
    const [, , , resource, id, action] = path.split('?')[0].split('/');
    if (path === '/api/v1/info') return ok(this.info());
    if (path === '/api/v1/instances' && method === 'GET') return ok(this.summaries());
    if (path === '/api/v1/move/received') return ok([]);
    if (path === '/api/v1/move/key')
      return ok({
        secret_key: 'AGE-SECRET-KEY-PQ-1DEMODEMODEMODEMODEMODEMODEMODEMODEMODEMODEMODEMODEMO',
        recipient: 'age1pq1' + 'demo'.repeat(488),
      });
    if (path === '/api/v1/move/unfinished') return ok([]);
    if (path === '/api/v1/move/unfinished/discard')
      return ok(this.startJob('move-discard', ['step-move-discard']));
    if (path.endsWith('/move-discard'))
      return ok(this.startJob('move-discard', ['step-move-discard']));
    if (path.endsWith('/backup-plan/run'))
      return ok(this.startJob('config-backup', ['step-move-package', 'step-backup-surplus']));
    if (path.endsWith('/backup-plan')) {
      const plan = method === 'PUT' ? body : null;
      return ok({ plan, last_at: null, last_try: null, last_error: null });
    }
    if (path === '/api/v1/move/import')
      return ok(
        this.startJob('move-import', [
          'step-move-open',
          'step-move-data',
          'step-move-secrets',
          'step-move-containers',
          'step-move-php',
          'step-move-program',
          'step-move-config',
          'step-move-database',
          'step-web-service',
          'step-permissions-hardened',
          'step-move-online',
          'step-move-leftovers',
          'step-check-deep',
        ]),
      );
    if (path.startsWith('/api/v1/move/sources')) {
      const source = {
        id: 'src1',
        host: 'old-nas.example.com',
        user: 'admin',
        created_at: now() - 600,
        expires_at: now() + 7 * 86400,
      };
      const rest = path.split('?')[0].split('/').slice(5);
      if (rest.length === 0) return ok(method === 'POST' ? source : [source]);
      if (method === 'DELETE') return ok({ removed: true });
      if (rest[1] === 'instances' && rest.length === 2)
        return ok(this.summaries().filter((i) => i.kind === 'native'));
      if (rest[1] === 'instances' && method === 'POST')
        return ok({ ...this.startJob('move-export', ['step-move-package']), state: 'done' });
      if (rest[1] === 'instances')
        return ok([
          {
            name: 'ncm-move-1766000000',
            dir: '/volume1/backup/ncm-move-1766000000',
            created_at: now() - 3600,
            kind: 'trial',
            size: 8.3e8,
            nextcloud_version: '35.0.4',
            exists: true,
            complete: true,
          },
        ]);
      if (rest[1] === 'step-up') return ok({ until: now() + 300 });
      if (rest[1] === 'jobs') return ok({ ...this.startJob('move-export', []), state: 'done' });
      if (rest[1] === 'fetch')
        return ok(
          this.startJob('move-fetch', [
            'step-move-fetch',
            'step-move-fetch',
            'step-move-fetch',
            'step-move-fetch',
            'step-move-fetch',
            'step-move-fetch-check',
          ]),
        );
    }
    if (path === '/api/v1/move/inspect')
      return ok(this.startJob('move-inspect', ['step-move-open', 'step-move-compare']));
    if (path === '/api/v1/move/passphrase')
      return ok({ passphrase: 'K7QX2M-9TRB4H-W3NZ6P-CDV8JA-5GYE1F-HQ0RMS-X4TB7N-2KWZ9V' });
    if (path === '/api/v1/instances/discover')
      return ok(
        this.startJob('discover', ['step-facts', 'step-discover', 'step-check', 'step-check']),
      );
    if (path === '/api/v1/redis')
      return ok({
        candidates: [
          {
            kind: 'container',
            name: 'forge-redis',
            host: '',
            port: 0,
            socket: '',
            usable: false,
            notes: ['redis-note-foreign-container'],
            version: null,
            running: true,
            password_set: false,
            maxmemory: null,
            policy: null,
            used_by: [],
            project: 'forge',
          },
        ],
        package_installed: false,
        package_source: this.synocommunity,
      } satisfies T.RedisSources);
    if (path === '/api/v1/package-sources/synocommunity') {
      const added = !this.synocommunity;
      this.synocommunity = true;
      return ok({ added });
    }
    if (path === '/api/v1/templates')
      return ok(
        (['recommended', 'lean', 'many_users'] as T.TemplateId[]).map((t) => ({
          id: t,
          title: `template-${t.replace('_', '-')}`,
          description: `template-${t.replace('_', '-')}-why`,
          profile: { ...this.profile(), template: t },
        })),
      );
    if (path.startsWith('/api/v1/validate')) return ok({ ok: true, issues: [] });
    if (resource === 'instances' && id) {
      const summary = this.summaries().find((s) => s.id === id);
      if (!summary) return { status: 404, body: { code: 'not-found', message: 'error-not-found' } };
      if (!action) {
        return ok({
          summary,
          profile: summary.adopted ? this.profile() : null,
          findings:
            summary.kind === 'native'
              ? this.findings
              : [
                  finding('perf.redis_memory', 'performance', 'info'),
                  finding('sec.https', 'security', 'ok'),
                ],
          observed: {
            nextcloud_version: '35.0.3',
            php_version: '8.4.28',
            maintenance: false,
            webroot: summary.path,
            datadirectory: '/volume1/nextcloud-data',
            web_service: {
              id: '123e4567-e89b-42d3-a456-426614174001',
              backend: 'apache',
              php_profile: 'Nextcloud',
            },
            portal: { id: 'p1', fqdn: 'cloud.example.com', https: true, hsts: true },
            database: {
              kind: 'mysql',
              version: '11.8.9-MariaDB',
              largest_tables: [
                ['oc_filecache', 304087040],
                ['oc_activity', 51380224],
                ['oc_files_metadata', 42991616],
              ],
              advice: [
                { id: 'Slow_query_ratio', value: 6.73, verdict: 'unindexed' },
                { id: 'Sort_rows', value: 7570, verdict: 'harmless' },
                { id: 'Handler_read_first_rate', value: 110, verdict: 'harmless' },
                { id: 'Handler_read_rnd_rate', value: 5799, verdict: 'harmless' },
                { id: 'Handler_read_rnd_next_rate', value: 158672, verdict: 'harmless' },
              ],
            },
            redis: { version: '8.2.1', used_memory: 2516582, maxmemory: 536870912, hit_rate: 0.96 },
            runtime: {
              opcache_used_percent: 51,
              opcache_hit_rate: 99.9,
              interned_used_percent: 39,
              apcu_used_percent: 22,
            },
            log: {
              groups: [
                {
                  source: 'apache',
                  kind: 'favicon-missing',
                  level: 'info',
                  sample: 'AH00128: File does not exist: /volume1/<path>',
                  count: 412,
                  last: now() - 60,
                  harmless: true,
                },
                {
                  source: 'nginx',
                  kind: 'fpm-socket-missing',
                  level: 'error',
                  sample:
                    'connect() to unix:/run/php-fpm/php-#.sock failed (2: No such file or directory)',
                  count: 7,
                  last: now() - 86400,
                  harmless: false,
                },
                {
                  source: 'nextcloud',
                  kind: 'session-expired',
                  level: 'error',
                  sample:
                    'OC\\Authentication\\Exceptions\\ExpiredTokenException: Could not find the session token to renew',
                  count: 18,
                  last: now() - 7200,
                  harmless: true,
                },
                {
                  source: 'nextcloud',
                  kind: 'login-failed',
                  level: 'warning',
                  sample: "Login failed: '<user>' (Remote IP: <ip>)",
                  count: 3,
                  last: now() - 3600,
                  harmless: false,
                },
              ],
            },
          },
        });
      }
      if (action.startsWith('check')) return ok(this.startJob('check', ['step-check'], id));
      if (action === 'adopt') {
        this.adoptedDocker = true;
        return ok(this.profile());
      }
      if (action === 'profile')
        return ok(method === 'PUT' ? { ok: true, issues: [] } : this.profile());
      if (action === 'logs') return this.logs(path.split('/logs/')[1], body);
      if (action === 'keep') return ok({ kept: (body as { key: string }).key });
      if (action === 'settings') {
        const st = (
          key: string,
          area: T.SettingsArea,
          current: string,
          recommended: string,
          importance: T.Importance,
          current_higher = false,
        ): T.SettingState => ({
          key,
          area,
          current,
          target: current,
          recommended,
          applied: true,
          own_choice: current !== recommended,
          recommendation_changed: false,
          importance,
          current_higher,
          kept: false,
        });
        const settings = [
          st('php.memory_limit', 'php', '20G', '1G', 'optional', true),
          st('php.opcache_memory_mb', 'php', '128', '256', 'useful'),
          st('nextcloud.loglevel', 'nextcloud', '0', '2', 'optional'),
          st(
            'kept.open_basedir',
            'php',
            '/proc/meminfo:/tmp:/var/services/web:/volume1/nextcloud-data:/volume1/docker/ncstack/sockets:/volume1/web/nextcloud',
            '/volume1/web/nextcloud:/volume1/nextcloud-data:/volume1/docker/ncstack/sockets:/tmp:/var/services/tmp:/proc/meminfo:/proc/cpuinfo:/var/services/web',
            'optional',
          ),
          st('nextcloud.background_mode', 'background_jobs', 'cron', 'cron', 'advised'),
          st('cache.locking', 'redis', 'true', 'true', 'advised'),
          st('cache.maxmemory_policy', 'redis', 'volatile-lru', 'noeviction', 'advised'),
          st(
            'database.transaction_isolation',
            'database',
            'REPEATABLE-READ',
            'READ-COMMITTED',
            'advised',
          ),
          st('database.buffer_pool_size', 'database', '128M', '1G', 'useful'),
          st('database.slow_log', 'database', 'true', 'false', 'optional'),
          {
            ...st('kept.leave_cron', 'background_jobs', 'true', 'false', 'useful'),
            differences: [
              {
                name: 'cron-command',
                current: '/usr/local/bin/php83 -f /volume1/web/nextcloud/cron.php',
                wanted: '/usr/local/bin/php84',
              },
              { name: 'cron-mail', current: 'false', wanted: 'true' },
            ],
          },
          {
            ...st('kept.leave_sysctl', 'system', 'true', 'false', 'optional'),
            differences: [
              { name: 'net.core.somaxconn', current: '128', wanted: '65535' },
              { name: 'vm.overcommit_memory', current: null, wanted: '1' },
            ],
          },
        ];
        return ok({
          settings,
          not_applied: 0,
          recommended: this.profile(),
          database_managed: false,
          database_snippet:
            '[mysqld]\ntransaction_isolation = READ-COMMITTED\ninnodb_buffer_pool_size = 1G\nmax_connections = 200\n',
        } satisfies T.SettingsReport);
      }
      if (action === 'plan' && (body as { own_php_profile?: boolean })?.own_php_profile) {
        return ok({
          id: 'plan-own',
          instance: 'demo',
          created_at: Math.floor(Date.now() / 1000),
          changes: [
            {
              id: 'o1',
              title: 'change-php-profile-own',
              args: { name: 'NC-cloud' },
              target: 'php-profile:NC-cloud',
              diff: '--- a/php-profile:NC-cloud\n+++ b/php-profile:NC-cloud\n@@ -1 +1 @@\n-php profile = Nextcloud\n+php profile = NC-cloud\n',
            },
          ],
          warnings: [],
          needs_step_up: true,
          maintenance: false,
        } satisfies T.Plan);
      }
      if (action === 'plan') {
        const wanted = (body as { findings?: string[] })?.findings ?? [];
        const all = wanted.length === 0;
        const changes: T.Change[] = [];
        if (
          all ||
          wanted.includes('perf.php_memory') ||
          wanted.includes('perf.output_buffering') ||
          wanted.includes('sec.open_basedir_typo')
        )
          changes.push({
            id: 'c1',
            title: 'change-php-profile',
            target: 'php-profile:Nextcloud',
            diff: '--- a/php-profile:Nextcloud\n+++ b/php-profile:Nextcloud\n@@ -1,4 +1,4 @@\n-memory_limit = 128M\n+memory_limit = 1G\n-output_buffering = 4096\n+output_buffering = off\n-open_basedir = /proc/meminfo:/dev/urandom:/tmp/var/services/web:/volume1/web/nextcloud\n+open_basedir = /volume1/web/nextcloud:/volume1/nextcloud-data:/tmp:/var/services/tmp:/dev/urandom:/proc/meminfo\n',
          });
        if (all || wanted.includes('perf.cli_extensions'))
          changes.push({
            id: 'c2',
            title: 'change-php-cli',
            target: '/usr/local/etc/php84/cli/conf.d/zz-nextcloud-manager.ini',
            diff: '+extension = apcu.so\n+extension = redis.so\n+apc.enable_cli = 1\n+memory_limit = 1G\n',
          });
        if (all || wanted.includes('upd.cron_task'))
          changes.push({
            id: 'c3',
            title: 'change-cron-task',
            target: 'dsm-task:Nextcloud cron (cloud)',
            diff: '+/usr/local/bin/php84 -d apc.enable_cli=1 -d memory_limit=1G -f /volume1/web/nextcloud/cron.php (5 min, on)\n',
          });
        if (all || wanted.includes('upd.eadir'))
          changes.push({
            id: 'c4',
            title: 'change-eadir',
            target: '/volume1/web/nextcloud',
            diff: '- 2 @eaDir\n',
          });
        if (all || wanted.includes('sec.https'))
          changes.push({
            id: 'c5',
            title: 'change-nc-system',
            target: 'occ',
            diff: '+ occ config:system:set overwriteprotocol --value=https --type=string\n',
          });
        return ok({
          id: `plan-${now()}`,
          instance: id,
          created_at: now(),
          changes,
          warnings: [],
          needs_step_up: all || wanted.includes('sec.permissions'),
          maintenance: changes.some((c) => c.title === 'change-php-profile'),
        } satisfies T.Plan);
      }
      if (action === 'apply')
        return ok(
          this.startJob(
            'apply',
            [
              'step-maintenance-on',
              'change-php-profile',
              'change-php-cli',
              'change-cron-task',
              'change-eadir',
              'step-maintenance-off',
              'step-check',
            ],
            id,
          ),
        );
      if (action === 'update' && method === 'GET')
        return ok({
          current: '35.0.3',
          next_major: 36,
          php_ok: true,
          database_ok: true,
          blockers: [],
        });
      if (action === 'update')
        return ok(
          this.startJob(
            'update',
            [
              'step-maintenance-on',
              'step-backup-database',
              'step-permissions-updater',
              'step-updater',
              'step-upgrade',
              'step-db-indices',
              'step-repair',
              'step-htaccess',
              'step-eadir',
              'step-permissions-hardened',
              'step-maintenance-off',
              'step-check-deep',
            ],
            id,
          ),
        );
      if (action === 'backups')
        return ok([
          {
            id: 'plan-1',
            instance: id,
            created_at: now() - 86400 * 2,
            reason: 'apply',
            items: [
              'php-profile:Nextcloud',
              '/usr/local/etc/php84/cli/conf.d/zz-nextcloud-manager.ini',
            ],
            restorable: true,
          },
        ]);
      if (action === 'restore')
        return ok(this.startJob('restore', ['step-restore', 'step-check'], id));
      if (action === 'move-packages' && method === 'POST')
        return ok(this.startJob('move-export', ['step-move-package'], id));
      if (action === 'move-packages' && method === 'DELETE') return ok({ removed: true });
      if (action === 'move-packages')
        return ok([
          {
            name: 'ncm-move-1766000000',
            dir: '/volume1/backup/ncm-move-1766000000',
            created_at: now() - 3600,
            kind: 'trial',
            size: 1.4e9,
            nextcloud_version: '35.0.3',
            exists: true,
            complete: true,
          },
        ]);
    }
    if (path === '/api/v1/install')
      return ok(
        this.startJob('install', [
          'step-folder-project',
          'step-folder-data',
          'step-secrets',
          'step-compose',
          'step-containers',
          'step-php-profile',
          'step-php-cli',
          'step-download',
          'step-nextcloud-install',
          'step-admin-password',
          'step-web-service',
          'step-nextcloud-config',
          'step-cron',
          'step-tuning',
          'step-permissions-hardened',
          'step-check-deep',
        ]),
      );
    if (resource === 'jobs' && id) {
      const job = this.progress(id);
      return job
        ? ok(job)
        : { status: 404, body: { code: 'job-missing', message: 'error-job-missing' } };
    }
    if (path === '/api/v1/jobs') return ok([...this.jobs.values()].map((j) => j.job));
    if (path === '/api/v1/auth/step-up') {
      this.stepUpUntil = now() + 300;
      return ok({ until: this.stepUpUntil });
    }
    if (path === '/api/v1/settings') {
      if (method === 'PUT') this.settings = body as T.Settings;
      return ok(this.settings);
    }
    if (path === '/api/v1/devices') return ok(this.devices);
    if (path === '/api/v1/devices/pairing') {
      const code = 'demo-Ab3dEf7hJk9mNp2qRs4t';
      return ok({
        code,
        expires_at: now() + 600,
        qr: JSON.stringify({
          v: 1,
          url: 'https://nas.example.com:5001/webman/3rdparty/NCManager/api.cgi',
          pin: 'ab12…',
          code,
          addresses: ['https://192.0.2.10:5001', 'https://nas.example.com:5001'],
        }),
      });
    }
    if (resource === 'devices' && method === 'DELETE') {
      this.devices = this.devices.filter((d) => d.id !== id);
      return ok({ removed: true });
    }
    if (path === '/api/v1/audit')
      return ok([
        {
          time: now() - 3600,
          user: 'admin',
          via: 'dsm_session',
          from: '192.0.2.10',
          action: 'apply',
          target: 'a1b2c3d4e5f6 plan-1',
          result: 'job apply-1',
        },
        {
          time: now() - 3700,
          user: 'admin',
          via: 'dsm_session',
          from: '192.0.2.10',
          action: 'step-up',
          target: '',
          result: 'ok',
        },
        {
          time: now() - 86400,
          user: 'admin',
          via: 'device:Phone',
          from: '198.51.100.20',
          action: 'check',
          target: 'a1b2c3d4e5f6',
          result: 'job check-1',
        },
      ]);
    if (path === '/api/v1/diagnostics' && method === 'GET')
      return ok([
        {
          id: '1',
          created_at: now() - 7200,
          size: 187_432,
          verified: true,
          file_name: 'diagnostic-report-1.tar.gz',
        },
      ]);
    if (path === '/api/v1/diagnostics')
      return ok(this.startJob('diagnostics', ['step-diagnostics']));
    if (path === '/api/v1/drift')
      return method === 'POST'
        ? ok(this.startJob('drift', ['step-check']))
        : ok({
            checked_at: now() - 1800,
            dsm_version: '7.3.2-86009',
            instances: { a1b2c3d4e5f6: [] },
          });
    if (path === '/api/v1/helper') return ok(this.info().helper);
    return { status: 404, body: { code: 'not-found', message: 'error-not-found' } };
  }

  async download(): Promise<void> {}
  async bytes(): Promise<Uint8Array> {
    return (await import('./demo-report')).demoReport();
  }
}

/** What checking a move package shows in the demo. */
function demoInspection(): T.MoveInspection {
  return {
    kind: 'trial',
    created_at: now() - 3600,
    manager_version: '0.5.1',
    nextcloud_version: '35.0.4',
    php_version: '8.4',
    database: 'mysql',
    database_version: '11.8.10-MariaDB',
    dsm_version: '7.4.1-90080 Update 2',
    architecture: 'x86_64',
    size: 8.3e8,
    hostname: 'cloud.example.com',
    webroot: '/volume1/web/nextcloud',
    data: '/volume1/nextcloud-data',
    project: '/volume1/docker/ncstack',
    backend: 'apache',
    php_profile: 'NC-nextcloud',
    hsts: true,
    trusted_domains: ['cloud.example.com'],
    secrets: ['db_password', 'db_root_password', 'redis_password'],
    config_files: ['config.php'],
    project_files: ['.env', 'compose.yaml', 'conf/mariadb.cnf', 'conf/redis.conf'],
    blocks: ['apache_user_conf', 'sysctl'],
    cron_tasks: ['Nextcloud cron'],
    apps: 51,
    program_files: 28759,
    program_bytes: 8.0e8,
    program_links: 121,
    program_refused: 0,
    database_bytes: 6.3e5,
    data_folders: 3,
    data_files: 81,
    data_bytes: 7.8e7,
    data_marker: true,
    checks: [
      { key: 'move-check-php', state: 'ok', args: { version: '8.4' } },
      { key: 'move-check-web-station', state: 'ok' },
      { key: 'move-check-apache', state: 'ok' },
      { key: 'move-check-container-manager', state: 'ok' },
      {
        key: 'move-check-volume',
        state: 'ok',
        args: { path: '/volume1/web/nextcloud', volume: '/volume1' },
      },
      {
        key: 'move-check-volume',
        state: 'ok',
        args: { path: '/volume1/nextcloud-data', volume: '/volume1' },
      },
      {
        key: 'move-check-space',
        state: 'ok',
        args: { need: '802000000', free: '420000000000', volume: '/volume1' },
      },
      {
        key: 'move-check-hostname-taken',
        state: 'warning',
        args: { hostname: 'cloud.example.com' },
      },
      {
        key: 'move-check-data-folder',
        state: 'info',
        args: { path: '/volume1/nextcloud-data', files: '81', bytes: '78000000' },
      },
      { key: 'move-check-certificate', state: 'info', args: { hostname: 'cloud.example.com' } },
    ],
  };
}
