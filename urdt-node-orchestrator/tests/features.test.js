// Golden tests for the feature-support table: every cell is re-measured
// against the real engine on every run, so the table cannot drift from reality.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { PROBES } from './feature-probes.js';
import { FLAVORS } from '../src/engines/common.js';
import { runEngine, validatePattern, validateAllFlavors } from '../src/engines/index.js';
import { feature_support, analyze_pattern } from '../native/urdt-wasm/urdt_core_rs.js';

const matrix = JSON.parse(feature_support());
const analyze = (pattern, flavor, flags = '') => JSON.parse(analyze_pattern(pattern, flavor, flags));

test('the support table and the probes cover the same features and flavors', () => {
  assert.deepEqual(Object.keys(PROBES).sort(), Object.keys(matrix.features).sort());
  assert.deepEqual(matrix.flavors, [...FLAVORS]);
});

test('the universal parser recognises the feature each probe exercises', () => {
  for (const [feature, probe] of Object.entries(PROBES)) {
    // Analyze in a flavor that supports the feature, so only syntax errors could fail here.
    const flavor = FLAVORS.find((f) => matrix.features[feature][f] === 'supported');
    const result = analyze(probe.pattern, flavor);
    assert.equal(result.isValid, true, `${feature}: ${result.error?.message}`);
    assert.ok(result.features.includes(feature), `${feature}: parser reported ${result.features}`);
  }
});

for (const flavor of FLAVORS) {
  test(`support table matches the real ${flavor} engine`, async () => {
    for (const [feature, probe] of Object.entries(PROBES)) {
      const r = await runEngine(flavor, { pattern: probe.dialects?.[flavor] ?? probe.pattern, target: probe.target });
      const matched = r.isValid && JSON.stringify(r.matches.map((m) => m.value)) === JSON.stringify(probe.expect);
      const measured = matched ? 'supported' : r.isValid ? 'different_meaning' : 'rejected';
      assert.equal(measured, matrix.features[feature][flavor], `${flavor} / ${feature}`);
    }
  });
}

test('the core accepts the PCRE2 constructs the old Rust-only parser rejected', () => {
  for (const pattern of ['(?<=a)b', '(a)\\1', 'a++', 'a\\Kb', '(a)?(?(1)b|c)']) {
    assert.equal(analyze(pattern, 'pcre2').isValid, true, pattern);
  }
});

test('Go and Rust are told exactly which feature they lack, and where', () => {
  const go = analyze('x(?<=a)b', 'go');
  assert.equal(go.isValid, false);
  assert.match(go.error.message, /lookbehind/);
  assert.equal(go.error.index, 1);

  const rust = analyze('(a)\\1', 'rust');
  assert.match(rust.error.message, /backreference/);
  assert.equal(rust.error.index, 3);
});

test('a different meaning is a warning, not an error', () => {
  const js = analyze('\\Aa', 'javascript');
  assert.equal(js.isValid, true);
  assert.equal(js.warnings[0].support, 'different_meaning');
  assert.deepEqual(js.warnings[0].span, [0, 2]);
});

test('validatePattern: the engine decides, the core explains', async () => {
  const go = await validatePattern('go', { pattern: '(?<=a)b' });
  assert.equal(go.isValid, false);
  assert.equal(go.warnings[0].feature, 'lookbehind');
  assert.equal(go.coreAgrees, true);
  assert.equal(go.ast.type, 'Concat');

  const pcre2 = await validatePattern('pcre2', { pattern: '(?<=a)b' });
  assert.equal(pcre2.isValid, true);
  assert.deepEqual(pcre2.warnings, []);
});

test('validateAllFlavors lists where a pattern is and is not valid', async () => {
  const out = await validateAllFlavors({ pattern: '(?<=a)b', source: 'pcre2' });
  // Go, Rust, POSIX, C++ and Emacs have no lookbehind, so the translator cannot express the pattern there.
  assert.deepEqual(out.notExpressibleIn.sort(), ['cpp', 'emacs', 'go', 'posix', 'rust']);
  assert.deepEqual(out.invalidIn, []);
  assert.equal(out.validIn.length, FLAVORS.length - 5);
  assert.ok(out.results.filter((r) => !r.skipped).every((r) => r.coreAgrees), 'static check agrees with every engine');

  // Validating as written, without translating, Go's own engine rejects it.
  const go = await validatePattern('go', { pattern: '(?<=a)b' });
  assert.equal(go.isValid, false);
});
