// The playground server: page, API, and the guards that keep other sites out.
import test, { after, before } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import { startServer } from '../src/serve.js';
import { stopHelpers } from '../src/engines/subprocess.js';

let server;
let port;
before(async () => {
  ({ server } = await startServer({ port: 0 }));
  ({ port } = server.address());
});
after(() => {
  server.close();
  stopHelpers();
});

// fetch() cannot set the Host header, so use node:http directly.
function call(path, { method = 'GET', headers = {}, body } = {}) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, path, method, headers: { host: `localhost:${port}`, ...headers } }, (res) => {
      let data = '';
      res.on('data', (chunk) => { data += chunk; });
      res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, body: data }));
    });
    req.on('error', reject);
    req.end(body);
  });
}
const json = (value) => ({ method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(value) });

test('serves the playground page with a strict content security policy', async () => {
  const res = await call('/');
  assert.equal(res.status, 200);
  assert.match(res.headers['content-type'], /^text\/html/);
  assert.match(res.headers['content-security-policy'], /default-src 'none'/);
  assert.match(res.body, /<title>URDT Playground<\/title>/);
});

test('serves the snippet module the page imports', async () => {
  const res = await call('/snippets.js');
  assert.equal(res.status, 200);
  assert.match(res.headers['content-type'], /^text\/javascript/);
  assert.match(res.body, /export function codeSnippet/);
});

test('serves the example library, filtered by the query', async () => {
  const res = await call('/api/examples?category=logs&use=extract');
  const body = JSON.parse(res.body);
  assert.equal(body.categories.length, 12);
  assert.ok(body.examples.length);
  assert.ok(body.examples.every((e) => e.category === 'logs' && e.use === 'extract'));
});

test('lists the flavors and the flags each supports, as plain arrays', async () => {
  const res = await call('/api/flavors');
  const info = JSON.parse(res.body);
  assert.equal(info.flavors.length, 13);
  assert.deepEqual(info.flags.posix, ['i', 'm']);
  assert.deepEqual(info.flags.ruby, ['i', 's', 'x']);
  assert.equal(info.timeoutMs, 200);
});

test('runs a batch: every flavor plus an explanation', async () => {
  const res = await call('/api/request', json([
    { pattern: '(?<y>\\d{4})', targetText: 'in 2024', flavor: 'all', source: 'pcre2' },
    { pattern: '(?<y>\\d{4})', mode: 'explain', flavor: 'pcre2' },
  ]));
  assert.equal(res.status, 200);
  const [all, explanation] = JSON.parse(res.body);
  assert.equal(all.results.length, 13);
  assert.ok(all.consensus.agreeOnMatches);
  assert.equal(all.results.find((r) => r.flavor === 'python').pattern, '(?P<y>\\d{4})');
  assert.ok(explanation.ok);
  assert.match(explanation.text, /named "y"/);
});

test('a malformed request is answered as an invalid result, not a crash', async () => {
  const res = await call('/api/request', json({ pattern: 1 }));
  assert.equal(res.status, 200);
  assert.match(JSON.parse(res.body).error.message, /"pattern" must be a string/);
  assert.equal((await call('/api/request', { ...json(null), body: '{nope' })).status, 400);
});

test('rejects other hosts (DNS rebinding) and non-JSON posts (cross-site forms)', async () => {
  assert.equal((await call('/', { headers: { host: 'evil.example' } })).status, 403);
  assert.equal((await call('/api/request', { method: 'POST', headers: { 'content-type': 'text/plain' }, body: '{}' })).status, 415);
  assert.equal((await call('/api/request')).status, 405);
  assert.equal((await call('/nowhere')).status, 404);
});

test('caps batch size and body size', async () => {
  const many = Array.from({ length: 33 }, () => ({ pattern: 'a', targetText: 'a' }));
  assert.equal((await call('/api/request', json(many))).status, 413);
  const huge = { pattern: 'a', targetText: 'a'.repeat(1_100_000) };
  assert.equal((await call('/api/request', json(huge))).status, 413);
});
