// The management API: what it stores, what it refuses, and that other sites
// cannot reach it. The database is chosen before the server is imported.
import test, { after, before } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const skip = process.getBuiltinModule?.('node:sqlite') ? false : 'node:sqlite is not in this Node';
const dir = mkdtempSync(path.join(tmpdir(), 'urdt-manage-'));
let server;
let port;
let stopHelpers;

before(async () => {
  if (skip) return;
  process.env.URDT_EXAMPLES_DB = path.join(dir, 'examples.db');
  const { startServer } = await import('../src/serve.js');
  ({ stopHelpers } = await import('../src/engines/subprocess.js'));
  ({ server } = await startServer({ port: 0 }));
  ({ port } = server.address());
});
after(() => {
  server?.close();
  stopHelpers?.();
  rmSync(dir, { recursive: true, force: true });
});

function call(method, url, body, headers = { 'content-type': 'application/json' }) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, path: url, method, headers: { host: `localhost:${port}`, ...headers } }, (res) => {
      let data = '';
      res.on('data', (chunk) => { data += chunk; });
      res.on('end', () => resolve({ status: res.statusCode, body: JSON.parse(data) }));
    });
    req.on('error', reject);
    req.end(body === undefined ? undefined : JSON.stringify(body));
  });
}

const mine = { id: 'my-digits', title: 'Digits', category: 'logs', use: 'find', flavor: 'pcre2', pattern: '\\d+', text: 'a1 b22' };

test('adds, edits, deletes and restores', { skip }, async () => {
  const added = await call('POST', '/api/examples', mine);
  assert.equal(added.status, 201);
  assert.deepEqual(added.body.example.matches, ['1', '22']);
  assert.equal(added.body.example.origin, 'custom');
  assert.equal((await call('POST', '/api/examples', mine)).status, 409);

  const edited = await call('PUT', '/api/examples/my-digits', { ...mine, text: 'x 333' });
  assert.deepEqual(edited.body.example.matches, ['333']);

  assert.equal((await call('DELETE', '/api/examples/my-digits')).status, 200);
  assert.equal((await call('PUT', '/api/examples/my-digits', mine)).status, 404);

  assert.equal((await call('DELETE', '/api/examples/date-iso')).status, 200);
  let list = (await call('GET', '/api/examples')).body;
  assert.equal(list.editable, true);
  assert.deepEqual(list.removed.map((e) => e.id), ['date-iso']);
  assert.equal((await call('POST', '/api/examples', { ...mine, id: 'date-iso' })).status, 409);
  assert.equal((await call('POST', '/api/examples/date-iso/restore', {})).status, 200);
  list = (await call('GET', '/api/examples')).body;
  assert.deepEqual(list.removed, []);
});

test('refuses bad input and requests another site could make', { skip }, async () => {
  for (const bad of [{ id: 'Bad Id' }, { pattern: '(' }, { category: 'nope' }, { use: 'nope' }, { flags: 'z' }, { title: ' ' }]) {
    assert.equal((await call('POST', '/api/examples', { ...mine, id: 'bad-one', ...bad })).status, 400, JSON.stringify(bad));
  }
  assert.equal((await call('POST', '/api/examples', mine, { 'content-type': 'text/plain' })).status, 415);
  assert.equal((await call('POST', '/api/examples/date-iso/restore', {}, {})).status, 415);
  assert.equal((await call('DELETE', '/api/examples/date-iso', undefined, { host: 'evil.test' })).status, 403);
});
