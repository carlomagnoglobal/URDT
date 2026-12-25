// Phase 6: the package is installable, ships what it needs and nothing else,
// and can tell a user which flavors are ready.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import * as urdt from '../src/index.js';

const cwd = new URL('..', import.meta.url);
const run = (args, env = {}) => execFileSync(process.execPath, args, { cwd, encoding: 'utf8', env: { ...process.env, ...env } });

test('the public API exports everything the declarations promise', () => {
  const expected = [
    'EXAMPLE_CATEGORIES', 'FLAG_SUPPORT', 'FLAVORS', 'MATCH_TIMEOUT_MS', 'USES', 'buildEngines', 'codeSnippet', 'doctor', 'explainPattern', 'getExample', 'handleRequest',
    'handleRequests', 'listExamples', 'normalizeRequest', 'renderDoctor', 'renderExplanation', 'runAllFlavors', 'runEngine',
    'startServer', 'stopHelpers', 'translatePattern', 'validateAllFlavors', 'validatePattern',
  ];
  assert.deepEqual(Object.keys(urdt).sort(), expected);
});

test('the packed tarball ships sources and the WASM core, never build outputs or tests', () => {
  const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';
  const [pack] = JSON.parse(execFileSync(npm, ['pack', '--dry-run', '--json'], { cwd, encoding: 'utf8' }));
  const files = pack.files.map((f) => f.path);
  for (const required of [
    'src/index.js', 'src/cli.js', 'src/serve.js', 'src/playground/index.html', 'src/examples/index.js', 'src/examples/logs.json', 'src/examples/support.json', 'types/index.d.ts', 'LICENSE', 'README.md',
    'native/urdt-wasm/urdt_core_rs.js', 'native/urdt-wasm/urdt_core_rs_bg.wasm', 'native/urdt-wasm/package.json',
    'engines/python/urdt_match.py', 'engines/java/UrdtMatch.java',
    // PCRE2, Go and POSIX ship prebuilt as WebAssembly, so they work with nothing but Node.
    'engines/run-wasi.mjs', 'engines/pcre2/urdt-pcre2.wasm', 'engines/go/urdt-go.wasm', 'engines/posix/urdt-posix.wasm',
  ]) {
    assert.ok(files.includes(required), `missing from package: ${required}`);
  }
  const unwanted = files.filter((f) => /(^tests\/|\/target\/|\/bin\/|\/obj\/|\/out\/|urdt-go$|urdt-cpp$|urdt-icu$|node_modules|\.test\.ts$)/.test(f));
  assert.deepEqual(unwanted, []);
});

test('doctor reports every flavor ready on a fully set-up machine', async () => {
  const entries = await urdt.doctor();
  assert.deepEqual(entries.map((e) => e.flavor), [...urdt.FLAVORS]);
  for (const e of entries) assert.equal(e.status, 'ready', `${e.flavor}: ${e.detail}`);
  const n = urdt.FLAVORS.length;
  assert.match(urdt.renderDoctor(entries), new RegExp(`${n} of ${n} flavors ready`));
});

test('doctor names a missing runtime and how to fix it', () => {
  let out;
  try {
    out = run(['src/cli.js', 'doctor', '--json'], { URDT_PYTHON: '/nonexistent/python3' });
    assert.fail('doctor should exit non-zero when a flavor is not ready');
  } catch (err) {
    out = err.stdout;
  }
  const python = JSON.parse(out).find((e) => e.flavor === 'python');
  assert.equal(python.status, 'missing');
  assert.equal(python.fix, 'install Python 3');
});

test('-F all skips an engine that is not set up here, instead of calling the pattern invalid', () => {
  const out = JSON.parse(run(['src/cli.js', '-p', 'a+', '-t', 'baa', '-F', 'all'], { URDT_PERL: '/nonexistent/perl' }));
  const perl = out.results.find((r) => r.flavor === 'perl');
  assert.equal(perl.skipped, true);
  assert.equal(perl.unavailable, true);
  assert.match(perl.reason, /not installed here.*urdt doctor/);
  assert.deepEqual(out.consensus.unavailableFlavors, ['perl']);
  assert.equal(out.consensus.agreeOnValidity, true);
});

test('build-engines rebuilds the compiled helpers and reports each one', () => {
  const results = urdt.buildEngines({ only: ['go'], log: () => {} });
  assert.deepEqual(results.map((r) => [r.flavor, r.status]), [['go', 'built']]);
});
