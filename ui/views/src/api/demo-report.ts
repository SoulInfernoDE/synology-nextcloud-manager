// A small diagnostic report for the demo, packed like a real one.

const FILES: Record<string, string> = {
  '_SUMMARY.txt': 'verification hits: 0\n',
  'dsm/VERSION': 'productversion="7.4.1"\nbuildnumber="90080"\nsmallfixnumber="2"\nos_name="DSM"\n',
  'dsm/hardware':
    '4\n              total        used        free\nMem:          19834        6120        1203\nmodel name\t: AMD Ryzen Embedded R1600\n',
  'dsm/packages':
    'NCManager-0.6.24-0001: Sets up, runs and maintains Nextcloud on DSM.\nWebStation-4.3.1-0530: \n',
  'dsm/network':
    '1: eth0 inet 192.0.2.10/24\nnameserver 192.0.2.1\nsearch domain1.example\n[exit 1]\n',
  'dsm-api/reverse-proxy.json': JSON.stringify({
    data: {
      entries: [
        {
          description: 'brand1 Talk',
          frontend: { fqdn: 'talk.domain1.example', port: 443, https: { hsts: true } },
          backend: { fqdn: 'localhost', port: 8081 },
        },
      ],
    },
    success: true,
  }),
  'nextcloud/native-nextcloud/occ-status.json':
    '{"installed":true,"versionstring":"35.0.4","maintenance":false,"needsDbUpgrade":false}',
  'nextcloud/native-nextcloud/php-binary': '/usr/local/bin/php84\nPHP 8.4.28 (cli)\n',
  'nextcloud/native-nextcloud/occ-setupchecks.json': JSON.stringify({
    security: {
      a: { name: 'HTTPS access and URLs', severity: 'success', description: null },
      b: {
        name: 'Second factor configuration',
        severity: 'warning',
        description:
          'Second factor providers are available but two-factor authentication is not enforced.',
      },
    },
  }),
  'nextcloud/native-nextcloud/occ-config-list.json': JSON.stringify({
    system: {
      trusted_domains: ['cloud.domain1.example'],
      dbtype: 'mysql',
      dbpassword: '***REMOVED SENSITIVE VALUE***',
      mail_from_address: 'user1@example.invalid',
      loglevel: 2,
    },
  }),
  'nextcloud/native-nextcloud/log-nextcloud-summary':
    'file size: 90050497 bytes, parsed entries: 44\n== by level\n     23 ERROR\n     21 WARN\n== top messages (normalized)\n     21 ERROR core Redis server went away\n',
  'db/container-nextcloud-db-variables': '11.8.10-MariaDB\ninnodb_buffer_pool_size\t1073741824\n',
  'cache/container-nextcloud-redis-info': '# Server\nredis_version:8.12.2\n',
};

export async function demoReport(): Promise<Uint8Array> {
  const encoder = new TextEncoder();
  const blocks: Uint8Array[] = [];
  for (const [path, text] of Object.entries(FILES)) {
    const body = encoder.encode(text);
    const head = new Uint8Array(512);
    head.set(encoder.encode(path));
    head.set(encoder.encode(body.length.toString(8).padStart(11, '0')), 124);
    head[156] = 48;
    const padded = new Uint8Array(Math.ceil(body.length / 512) * 512);
    padded.set(body);
    blocks.push(head, padded);
  }
  blocks.push(new Uint8Array(1024));
  const packed = new Blob(blocks as BlobPart[]).stream().pipeThrough(new CompressionStream('gzip'));
  return new Uint8Array(await new Response(packed).arrayBuffer());
}
