// `urdt serve`: the playground, a local web page that runs a pattern on every
// flavor side by side. Plain node:http, no dependencies.
//
//   GET  /             the page (src/playground/index.html)
//   GET  /snippets.js  the code-snippet module the page imports (src/snippets.js)
//   GET  /api/flavors  flavors and the flags each one supports
//   GET  /api/examples the example library; ?category= &use= &search= filter it
//   With URDT_EXAMPLES_DB set, it can also be changed:
//   POST   /api/examples               add
//   PUT    /api/examples/<id>          replace
//   DELETE /api/examples/<id>          delete (a shipped one is only hidden)
//   POST   /api/examples/<id>/restore  put a shipped one back
//   POST /api/request  a JSON request, or an array of them (see request.js)
//
// It listens on 127.0.0.1 by default, since it runs engines for whoever calls
// it. Two checks keep other websites open in the same browser out:
// - the Host header must name this machine, which stops DNS rebinding;
// - POST bodies must be application/json, which a cross-site page cannot send
//   without a CORS preflight, and this server answers none.
import http from 'node:http';
import { readFile } from 'node:fs/promises';
import { FLAVORS, FLAG_SUPPORT, MATCH_TIMEOUT_MS } from './engines/common.js';
import { handleRequests } from './request.js';
import {
  EXAMPLE_CATEGORIES, USES, examplesEditable, getExample, listExamples, removeExample, removedExamples, restoreExample, saveExample,
} from './examples/index.js';
import { prepareExample } from './examples/manage.js';

const PAGE = new URL('./playground/index.html', import.meta.url);
const SNIPPETS = new URL('./snippets.js', import.meta.url);
const MAX_BODY = 1_000_000; // bytes
const MAX_BATCH = 32; // requests per POST
const LOCAL_HOSTS = new Set(['localhost', '127.0.0.1', '[::1]']);

function send(res, status, body, type = 'application/json; charset=utf-8') {
  const data = typeof body === 'string' ? body : JSON.stringify(body);
  res.writeHead(status, {
    'content-type': type,
    'cache-control': 'no-store',
    'x-content-type-options': 'nosniff',
    'referrer-policy': 'no-referrer',
  });
  res.end(data);
}

// An oversized body is read to the end but not kept, so the client still gets
// its 413 instead of a reset connection.
function readBody(req) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let size = 0;
    req.on('data', (chunk) => {
      size += chunk.length;
      if (size <= MAX_BODY) chunks.push(chunk);
    });
    req.on('end', () => (size > MAX_BODY
      ? reject(Object.assign(new Error(`request body over ${MAX_BODY} bytes`), { status: 413 }))
      : resolve(Buffer.concat(chunks).toString('utf8'))));
    req.on('error', reject);
  });
}

/** The host name in a Host header, without its port. */
function hostName(header = '') {
  return header.startsWith('[') ? header.slice(0, header.indexOf(']') + 1) : header.split(':')[0];
}

// Changes to the library. PUT and DELETE always need a CORS preflight, which is
// never answered; POST must be JSON for the same reason.
async function changeExample(req, res, id, restore) {
  if (!examplesEditable) return send(res, 403, { error: 'examples are read-only; set URDT_EXAMPLES_DB to change them' });
  if (req.method !== 'DELETE' && !(req.headers['content-type'] ?? '').startsWith('application/json')) {
    return send(res, 415, { error: 'content-type must be application/json' });
  }
  if (restore && req.method === 'POST') {
    const example = restoreExample(id);
    return example ? send(res, 200, { example }) : send(res, 404, { error: 'not a shipped example' });
  }
  if (req.method === 'DELETE' && id && !restore) {
    return removeExample(id) ? send(res, 200, { removed: id }) : send(res, 404, { error: 'no such example' });
  }
  const adding = req.method === 'POST' && !id;
  if (!adding && !(req.method === 'PUT' && id && !restore)) return send(res, 405, { error: 'method not allowed' });
  let input;
  try {
    input = JSON.parse(await readBody(req));
  } catch (err) {
    return send(res, err.status ?? 400, { error: err.status ? err.message : 'body is not valid JSON' });
  }
  const { example, problem } = await prepareExample(adding ? input : { ...input, id });
  if (problem) return send(res, 400, { error: problem });
  // Checked after the await, so two requests cannot both add the same id.
  if (adding && (getExample(example.id) || removedExamples().some((e) => e.id === example.id))) {
    return send(res, 409, { error: `there is already an example with the id '${example.id}'` });
  }
  if (!adding && !getExample(id)) return send(res, 404, { error: 'no such example' });
  return send(res, adding ? 201 : 200, { example: saveExample(example) });
}

export function createPlaygroundHandler({ allowedHosts = LOCAL_HOSTS } = {}) {
  return async (req, res) => {
    try {
      if (!allowedHosts.has(hostName(req.headers.host).toLowerCase())) {
        return send(res, 403, { error: 'unexpected Host header' });
      }
      const { pathname, searchParams } = new URL(req.url, 'http://localhost');
      if (req.method === 'GET' && (pathname === '/' || pathname === '/index.html')) {
        const csp = "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; img-src data:; base-uri 'none'; form-action 'none'";
        res.setHeader('content-security-policy', csp);
        return send(res, 200, await readFile(PAGE, 'utf8'), 'text/html; charset=utf-8');
      }
      if (req.method === 'GET' && pathname === '/snippets.js') {
        return send(res, 200, await readFile(SNIPPETS, 'utf8'), 'text/javascript; charset=utf-8');
      }
      if (req.method === 'GET' && pathname === '/api/flavors') {
        const flags = Object.fromEntries(Object.entries(FLAG_SUPPORT).map(([flavor, set]) => [flavor, [...set]]));
        return send(res, 200, { flavors: FLAVORS, flags, timeoutMs: MATCH_TIMEOUT_MS });
      }
      if (req.method === 'GET' && pathname === '/api/examples') {
        const examples = listExamples(Object.fromEntries(searchParams));
        const removed = removedExamples().map(({ id, title }) => ({ id, title }));
        return send(res, 200, { categories: EXAMPLE_CATEGORIES, uses: USES, editable: examplesEditable, removed, examples });
      }
      const change = pathname.match(/^\/api\/examples(?:\/([a-z0-9-]+)(\/restore)?)?$/);
      if (change) return await changeExample(req, res, change[1], Boolean(change[2]));
      if (pathname === '/api/request') {
        if (req.method !== 'POST') return send(res, 405, { error: 'use POST' });
        if (!(req.headers['content-type'] ?? '').startsWith('application/json')) {
          return send(res, 415, { error: 'content-type must be application/json' });
        }
        let input;
        try {
          input = JSON.parse(await readBody(req));
        } catch (err) {
          return send(res, err.status ?? 400, { error: err.status ? err.message : 'body is not valid JSON' });
        }
        if (Array.isArray(input) && input.length > MAX_BATCH) {
          return send(res, 413, { error: `at most ${MAX_BATCH} requests per call` });
        }
        return send(res, 200, await handleRequests(input));
      }
      return send(res, 404, { error: 'not found' });
    } catch (err) {
      return send(res, 500, { error: err.message });
    }
  };
}

/**
 * Start the playground. Resolves once listening, with the server and its URL.
 * `port: 0` picks a free port.
 */
export function startServer({ port = 4870, host = '127.0.0.1' } = {}) {
  const allowedHosts = new Set(LOCAL_HOSTS);
  if (!['127.0.0.1', '::1', 'localhost'].includes(host)) allowedHosts.add(host.toLowerCase());
  const server = http.createServer(createPlaygroundHandler({ allowedHosts }));
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, host, () => {
      const { port: actual } = server.address();
      const shown = host.includes(':') ? `[${host}]` : host;
      resolve({ server, url: `http://${shown}:${actual}/` });
    });
  });
}
