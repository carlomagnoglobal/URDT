import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FLAVORS } from '../src/engines/common.js';
import { runEngine, runAllFlavors } from '../src/engines/index.js';
import { runJavaScript } from '../src/engines/javascript.js';

const values = (r) => r.matches.map((m) => m.value);
// Emacs writes these with its own syntax: no \\d, and groups are \\( \\).
const EMACS = { '\\d+': '[0-9]+', '(ab': '\\(ab' };
const spelled = (flavor, pattern) => (flavor === 'emacs' ? EMACS[pattern] ?? pattern : pattern);
const indexes = (r) => r.matches.map((m) => m.index);

test('every flavor finds the same numbers with the same indexes', async () => {
  for (const flavor of FLAVORS) {
    const r = await runEngine(flavor, { pattern: spelled(flavor, '\\d+'), target: 'a1 bb22 c333' });
    assert.equal(r.isValid, true, `${flavor}: ${r.error?.message}`);
    assert.deepEqual(values(r), ['1', '22', '333'], flavor);
    assert.deepEqual(indexes(r), [1, 5, 9], flavor);
  }
});

test('write once in JavaScript syntax, run on every flavor', async () => {
  const out = await runAllFlavors({
    pattern: '(?<y>\\d{4})-(?<m>\\d{2})',
    source: 'javascript',
    target: 'Released 2024-05 and 😀 2025-11',
  });
  for (const r of out.results) {
    assert.equal(r.isValid, true, `${r.flavor}: ${r.error?.message}`);
    assert.deepEqual(values(r), ['2024-05', '2025-11'], r.flavor);
    assert.deepEqual(indexes(r), [9, 24], `${r.flavor} UTF-16 indexes`);
    assert.equal(r.matches[1].groups.m, '11', r.flavor);
  }
  assert.equal(out.consensus.agreeOnMatches, true);
  assert.equal(out.consensus.agreeOnValidity, true);
});

test('Python-style named groups translate to every flavor that has backreferences', async () => {
  const out = await runAllFlavors({ pattern: '(?P<w>ab)(?P=w)', source: 'python', target: 'xababx' });
  // Go (RE2), Rust (regex) and POSIX ERE have no (working) backreferences, so the
  // translator refuses them up front, with a reason, instead of handing them a broken pattern.
  const noBackrefs = new Set(['go', 'rust', 'posix']);
  for (const r of out.results) {
    if (noBackrefs.has(r.flavor)) {
      assert.equal(r.skipped, true, `${r.flavor} should be refused`);
      assert.match(r.reason, /not supported by (go|rust|posix)/);
      continue;
    }
    assert.equal(r.isValid, true, `${r.flavor}: ${r.error?.message}`);
    assert.deepEqual(values(r), ['abab'], r.flavor);
  }
});

test('a pattern a flavor cannot express is reported, not guessed', async () => {
  const out = await runAllFlavors({ pattern: '(?>a)b', source: 'pcre2', target: 'ab' });
  const js = out.results.find((r) => r.flavor === 'javascript');
  assert.equal(js.skipped, true);
  assert.match(js.reason, /not supported by javascript/);
});

test('Perl-only syntax works in Perl and is reported by JavaScript', async () => {
  const perl = await runEngine('perl', { pattern: 'a\\Kb', target: 'ab' });
  assert.equal(perl.isValid, true);
  assert.deepEqual(values(perl), ['b']);
  assert.deepEqual(indexes(perl), [1]);
  // JavaScript reads \K as a literal K (Annex B), so the same pattern is valid but matches nothing.
  const js = await runEngine('javascript', { pattern: 'a\\Kb', target: 'ab' });
  assert.equal(js.isValid, true);
  assert.deepEqual(values(js), []);
});

test('native syntax of one flavor is rejected by another, as it would be', async () => {
  const r = await runEngine('python', { pattern: '(?<y>a)', target: 'a' });
  assert.equal(r.isValid, false);
});

test('flags apply the same way across flavors', async () => {
  for (const flavor of FLAVORS) {
    const r = await runEngine(flavor, { pattern: 'a', flags: 'i', target: 'aA' });
    assert.equal(r.matches.length, 2, flavor);
  }
});

test('unsupported flags are rejected per flavor', async () => {
  const r = await runEngine('javascript', { pattern: 'a', flags: 'x', target: 'a' });
  assert.equal(r.isValid, false);
  assert.match(r.error.message, /'x'/);
});

test('invalid patterns are reported on every flavor', async () => {
  for (const flavor of FLAVORS) {
    const r = await runEngine(flavor, { pattern: spelled(flavor, '(ab'), target: 'ab' });
    assert.equal(r.isValid, false, flavor);
    assert.ok(r.error?.message, flavor);
  }
});

test('catastrophic backtracking is stopped by the 200ms budget', async () => {
  const r = await runJavaScript('(a+)+$', '', 'a'.repeat(32) + '!', { timeoutMs: 200 });
  assert.equal(r.isValid, false);
  assert.match(r.error.message, /exceeded 200ms/);
});

test('Ruby rejects the m flag, because its anchors are always line-based', async () => {
  const r = await runEngine('ruby', { pattern: 'a', flags: 'm', target: 'a' });
  assert.equal(r.isValid, false);
  assert.match(r.error.message, /'m'/);
});

test('Go has no extended mode, so x is rejected there', async () => {
  const r = await runEngine('go', { pattern: 'a', flags: 'x', target: 'a' });
  assert.equal(r.isValid, false);
});

test('Rust, Java, Ruby and Go match the same text as the older flavors', async () => {
  for (const flavor of ['rust', 'java', 'ruby', 'go']) {
    const r = await runEngine(flavor, { pattern: '(?<y>\\d{4})', target: 'in 2024 and 1999' });
    assert.equal(r.isValid, true, `${flavor}: ${r.error?.message}`);
    assert.deepEqual(values(r), ['2024', '1999'], flavor);
    assert.equal(r.matches[0].groups.y, '2024', flavor);
  }
});

test('JavaScript engine works when Node runs with --input-type=module', async () => {
  const { execFileSync } = await import('node:child_process');
  const script = `
    import { runJavaScript } from './src/engines/javascript.js';
    const r = await runJavaScript('\\\\d+', '', 'a1');
    console.log(JSON.stringify(r));`;
  const out = JSON.parse(execFileSync(process.execPath, ['--input-type=module', '-e', script], {
    cwd: new URL('..', import.meta.url),
    encoding: 'utf8',
  }));
  assert.equal(out.isValid, true, out.error?.message);
  assert.deepEqual(out.matches.map((m) => m.value), ['1']);
});
