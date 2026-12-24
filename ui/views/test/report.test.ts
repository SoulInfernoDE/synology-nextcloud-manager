import assert from 'node:assert/strict';
import { test } from 'node:test';
import { demoReport } from '../src/api/demo-report.ts';
import { json, overview, readReport, search, section } from '../src/lib/report.ts';

test('a report is unpacked and put in order', async () => {
  const files = await readReport(await demoReport());
  const o = overview(files);
  assert.equal(o.dsm, '7.4.1-90080 Update 2');
  assert.equal(o.clean, true);
  assert.deepEqual(o.failed, ['dsm/network']);
  const [i] = o.installations;
  assert.equal(`${i.name} ${i.version} ${i.php} ${i.errors}`, 'nextcloud 35.0.4 8.4.28 23');
  assert.deepEqual(
    i.checks.map((c) => c.severity),
    ['warning'],
  );
  assert.equal(section('nextcloud/native-x/log-nextcloud-summary'), 'logs');
  assert.equal(section('dsm-api/reverse-proxy.json'), 'network');
  assert.equal(section('something/new'), 'other');
});

test('the search finds words in every file and in names', async () => {
  const files = await readReport(await demoReport());
  assert.ok(search(files, 'DOMAIN1').length >= 3);
  assert.equal(search(files, 'alice').length, 0);
  assert.equal(search(files, 'x').length, 0, 'one letter is no search');
  assert.equal(search(files, 'e', 5).length <= 5, true);
});

test('other files are refused', async () => {
  await assert.rejects(readReport(new Uint8Array([1, 2, 3])));
  const packed = new Blob([new Uint8Array(1024)]).stream();
  const gz = await new Response(packed.pipeThrough(new CompressionStream('gzip'))).arrayBuffer();
  await assert.rejects(readReport(new Uint8Array(gz)), /no report/);
});

test('JSON is read around the words of a tool', () => {
  assert.deepEqual(json('Notice\n{"a":[1]}\n[exit 1]\n'), { a: [1] });
  assert.equal(json('memory_limit = 1G'), undefined);
  assert.equal(json('[section]\nkey = 1'), undefined);
});
