// Phase 2: every backtracking engine is stopped at the 200ms budget, and the
// persistent helpers stay fast and correct across calls.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { performance } from 'node:perf_hooks';
import { MATCH_TIMEOUT_MS } from '../src/engines/common.js';
import { runEngine } from '../src/engines/index.js';

// The backreference defeats the anti-backtracking caches in Perl, Java and
// Ruby, so this runs away on every backtracking engine (plain (a+)+$ does not).
const HOSTILE = { pattern: '(a+)+\\1$', target: `${'a'.repeat(30)}!` };
// The same pattern in Emacs's syntax, where groups are written \\( \\).
const HOSTILE_IN = { emacs: '\\(a+\\)+\\1$' };

// Wall-clock ceiling: 200ms budget + 50ms watchdog grace, plus headroom for slow CI machines.
const CEILING_MS = 450;

// How each engine stops a runaway match.
const STOPPED_BY = {
  // PCRE2's limit counts steps, not time: on a fast machine it fires first
  // (about 185 ms here); on a slower one the watchdog does. Both are correct stops.
  pcre2: 'its own match limit or the watchdog',
  perl: 'the watchdog',
  python: 'the watchdog',
  '.NET': 'its native timeout',
  java: 'its native timeout',
  ruby: 'its native timeout',
  icu: 'its native timeout',
  cpp: 'the watchdog',
  emacs: 'the watchdog',
};

for (const [flavor, mechanism] of Object.entries(STOPPED_BY)) {
  test(`${flavor}: a catastrophic pattern is stopped by ${mechanism}, and the next call works`, async () => {
    await runEngine(flavor, { pattern: 'a', target: 'a' }); // start the helper outside the measurement

    const started = performance.now();
    const r = await runEngine(flavor, { ...HOSTILE, pattern: HOSTILE_IN[flavor] ?? HOSTILE.pattern });
    const wallMs = performance.now() - started;

    assert.equal(r.isValid, false, `${flavor} finished instead of being stopped`);
    assert.ok(wallMs < CEILING_MS, `${flavor} took ${Math.round(wallMs)}ms`);
    if (flavor === 'pcre2') {
      assert.ok(r.timedOut || /match limit/.test(r.error.message), `pcre2 stopped for another reason: ${r.error.message}`);
    } else {
      assert.equal(r.timedOut, true);
      assert.match(r.error.message, /exceeded 200ms/);
    }

    const next = await runEngine(flavor, { pattern: flavor === 'emacs' ? '[0-9]+' : '\\d+', target: 'a1 b22' });
    assert.deepEqual(next.matches.map((m) => m.value), ['1', '22'], `${flavor} after the timeout`);
  });
}

test('the budget is configurable per call', async () => {
  const started = performance.now();
  const r = await runEngine('python', { ...HOSTILE, timeoutMs: 50 });
  assert.equal(r.timedOut, true);
  assert.match(r.error.message, /exceeded 50ms/);
  assert.ok(performance.now() - started < CEILING_MS);
});

test('helper startup does not count against the match budget', async () => {
  // .NET has the slowest startup; its first call must still report only match time.
  const r = await runEngine('.NET', { pattern: 'b', target: 'ab' });
  assert.equal(r.isValid, true);
  assert.ok(r.metrics.executionTimeMs < MATCH_TIMEOUT_MS, `first call reported ${r.metrics.executionTimeMs}ms`);
});

test('a warm helper answers in a few milliseconds', async () => {
  await runEngine('java', { pattern: 'a', target: 'a' });
  const r = await runEngine('java', { pattern: '(?<y>\\d{4})', target: 'in 2024' });
  assert.equal(r.matches[0].groups.y, '2024');
  assert.ok(r.metrics.executionTimeMs < 50, `warm call took ${r.metrics.executionTimeMs}ms`);
});

test('concurrent calls to one helper each get their own reply', async () => {
  const targets = Array.from({ length: 25 }, (_, i) => `id-${i}-${'x'.repeat(i)}`);
  const results = await Promise.all(targets.map((target) => runEngine('ruby', { pattern: 'id-(\\d+)', target })));
  results.forEach((r, i) => assert.equal(r.matches[0].value, `id-${i}`));
});

test('a timeout in one helper does not disturb calls queued behind it', async () => {
  const [hostile, after] = await Promise.all([
    runEngine('perl', HOSTILE),
    runEngine('perl', { pattern: 'b', target: 'ab' }),
  ]);
  assert.equal(hostile.timedOut, true);
  assert.equal(after.isValid, true);
  assert.equal(after.matches[0].index, 1);
});

test('linear-time engines finish the same pattern family without a timeout', async () => {
  // Go and Rust reject backreferences outright, and (a+)+$ runs in linear time on
  // them. musl's POSIX engine does not backtrack either.
  for (const flavor of ['go', 'rust', 'posix']) {
    const r = await runEngine(flavor, { pattern: '(a+)+$', target: `${'a'.repeat(5000)}!` });
    assert.equal(r.isValid, true, flavor);
    assert.deepEqual(r.matches, [], flavor);
  }
});
