// Phase 3: every flavor's output satisfies the spec's URDTResponse contract,
// requests can be sent as JSON, and error positions are real UTF-16 offsets.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { FLAVORS } from '../src/engines/common.js';
import { runEngine, runAllFlavors } from '../src/engines/index.js';
import { handleRequest, handleRequests } from '../src/request.js';

const utf16Length = (s) => s.length; // JavaScript strings are UTF-16

/**
 * Spec §5.2 URDTResponse, plus URDT's documented extras (truncated, timedOut,
 * error.indexSource). Unmatched groups are null, not undefined (JSON has no
 * undefined). Returns the list of problems; empty means valid.
 */
function responseProblems(r, pattern) {
  const problems = [];
  const expect = (ok, what) => { if (!ok) problems.push(what); };
  const isObject = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);

  expect(isObject(r), 'response is an object');
  if (!isObject(r)) return problems;
  expect(typeof r.flavor === 'string', 'flavor is a string');
  expect(typeof r.isValid === 'boolean', 'isValid is a boolean');
  expect(typeof r.truncated === 'boolean', 'truncated is a boolean');
  expect(typeof r.timedOut === 'boolean', 'timedOut is a boolean');

  if (r.isValid) {
    expect(r.error === null, 'a valid response has error: null');
  } else {
    expect(isObject(r.error), 'an invalid response has an error object');
    if (isObject(r.error)) {
      expect(typeof r.error.message === 'string' && r.error.message.length > 0, 'error.message is a non-empty string');
      expect(Number.isInteger(r.error.index) && r.error.index >= 0, 'error.index is a non-negative integer');
      expect(r.error.index <= utf16Length(pattern), `error.index ${r.error.index} lies within the pattern`);
      expect(['engine', 'core', 'none'].includes(r.error.indexSource), 'error.indexSource is engine, core or none');
    }
  }

  expect(isObject(r.metrics), 'metrics is an object');
  if (isObject(r.metrics)) {
    expect(typeof r.metrics.executionTimeMs === 'number' && r.metrics.executionTimeMs >= 0, 'metrics.executionTimeMs is a non-negative number');
    expect(r.metrics.stepsTaken === undefined || Number.isInteger(r.metrics.stepsTaken), 'metrics.stepsTaken is omitted or an integer');
  }

  expect(Array.isArray(r.matches), 'matches is an array');
  for (const m of r.matches ?? []) {
    expect(typeof m.value === 'string', 'match.value is a string');
    expect(Number.isInteger(m.index) && m.index >= 0, 'match.index is a non-negative integer');
    expect(isObject(m.groups), 'match.groups is an object');
    for (const v of Object.values(m.groups ?? {})) {
      expect(v === null || typeof v === 'string', 'group values are strings or null');
    }
  }
  if (!r.isValid) expect(r.matches.length === 0, 'an invalid response has no matches');
  return problems;
}

// Each case exercises a different path: success with groups, a syntax error,
// a rejected flag, a non-ASCII pattern, and a runaway match.
const CASES = [
  { name: 'match with groups', pattern: '(?<w>\\w)(\\d)', target: 'a1 é2' },
  { name: 'syntax error', pattern: 'ab(cd', target: 'x' },
  { name: 'unsupported or valid flag', pattern: 'a', flags: 'x', target: 'a' },
  { name: 'non-ASCII syntax error', pattern: '😀ab(cd', target: 'x' },
  { name: 'runaway match', pattern: '(a+)+\\1$', target: `${'a'.repeat(30)}!` },
];

for (const flavor of FLAVORS) {
  test(`${flavor}: every response satisfies the URDTResponse contract`, async () => {
    for (const c of CASES) {
      const r = await runEngine(flavor, { pattern: c.pattern, flags: c.flags ?? '', target: c.target });
      assert.deepEqual(responseProblems(r, c.pattern), [], `${flavor} / ${c.name}: ${JSON.stringify(r.error)}`);
    }
  });
}

test('multi-flavor results satisfy the contract too', async () => {
  const out = await runAllFlavors({ pattern: '(?<y>\\d{4})', source: 'javascript', target: 'in 2024' });
  for (const r of out.results.filter((x) => !x.skipped)) {
    assert.deepEqual(responseProblems(r, r.pattern), [], r.flavor);
  }
});

test('no engine exposes a step count, so stepsTaken is omitted everywhere', async () => {
  for (const flavor of FLAVORS) {
    const r = await runEngine(flavor, { pattern: 'a', target: 'a' });
    assert.equal('stepsTaken' in r.metrics, false, flavor);
  }
});

// ---- error positions ----------------------------------------------------

test('engine positions are converted to UTF-16 offsets', async () => {
  // In "😀ab(cd" the emoji is 2 UTF-16 units, 4 UTF-8 bytes and 1 code point.
  const at = async (flavor, pattern) => (await runEngine(flavor, { pattern, target: 'x' })).error;
  assert.deepEqual(await at('pcre2', '😀ab(cd'), { message: 'PCRE2: error compiling pattern at offset 9: missing closing parenthesis', index: 7, indexSource: 'engine' },
    'PCRE2 reports a byte offset (9); URDT converts it');
  assert.equal((await at('python', '😀ab(cd')).index, 4, 'Python reports a code-point offset (3)');
  assert.equal((await at('rust', '😀ab(cd')).index, 4, 'Rust reports a byte offset (6)');
});

test("Perl's position is read from its <-- HERE marker", async () => {
  const e = (await runEngine('perl', { pattern: 'ab(cd', target: 'x' })).error;
  assert.match(e.message, /<-- HERE/);
  assert.equal(e.index, 3);
  assert.equal(e.indexSource, 'engine');
});

test('engines with no position get one from the core parser, labeled as such', async () => {
  for (const flavor of ['javascript', 'ruby', 'go']) {
    const e = (await runEngine(flavor, { pattern: '😀ab(cd', target: 'x' })).error;
    assert.equal(e.indexSource, 'core', flavor);
    assert.equal(e.index, 4, `${flavor}: the unclosed group starts at UTF-16 offset 4`);
  }
});

test('errors that are not about a place in the pattern say so', async () => {
  const timedOut = await runEngine('python', { pattern: '(a+)+\\1$', target: `${'a'.repeat(30)}!` });
  assert.deepEqual([timedOut.error.index, timedOut.error.indexSource], [0, 'none']);
  const badFlag = await runEngine('go', { pattern: 'a', flags: 'x', target: 'a' });
  assert.deepEqual([badFlag.error.index, badFlag.error.indexSource], [0, 'none']);
});

// ---- JSON requests --------------------------------------------------------

test('a spec-shaped request (targetText) runs on its flavor', async () => {
  const r = await handleRequest({ pattern: '(?P<y>\\d{4})', flags: '', targetText: 'in 2024', flavor: 'python' });
  assert.equal(r.flavor, 'python');
  assert.equal(r.matches[0].groups.y, '2024');
  assert.deepEqual(responseProblems(r, '(?P<y>\\d{4})'), []);
});

test('requests accept target as an alias, flavor "all", and validate mode', async () => {
  const one = await handleRequest({ pattern: 'b', target: 'ab', flavor: 'go' });
  assert.equal(one.matches[0].index, 1);

  const all = await handleRequest({ pattern: '(?<y>\\d)', targetText: 'x1', flavor: 'all' });
  assert.equal(all.results.length, FLAVORS.length);
  assert.equal(all.consensus.agreeOnMatches, true);

  const check = await handleRequest({ mode: 'validate', pattern: '(?<=a)b', flavor: 'go' });
  assert.equal(check.isValid, false);
  assert.equal(check.warnings[0].feature, 'lookbehind');
});

test('an array of requests gives an array of results, in order', async () => {
  const out = await handleRequests([
    { pattern: 'a', targetText: 'aa', flavor: 'ruby' },
    { pattern: 'b', targetText: 'ab', flavor: 'java' },
  ]);
  assert.deepEqual(out.map((r) => [r.flavor, r.matches.length]), [['ruby', 2], ['java', 1]]);
});

test('malformed requests are rejected with a clear message, never thrown', async () => {
  const cases = [
    [null, /JSON object/],
    [{ targetText: 'x' }, /"pattern" must be a string/],
    [{ pattern: 'a' }, /"targetText" must be a string/],
    [{ pattern: 'a', targetText: 'a', flavor: 'cobol' }, /"flavor" must be one of/],
    [{ pattern: 'a', targetText: 'a', timeoutMs: -5 }, /"timeoutMs"/],
    [{ pattern: 'a', targetText: 'a', mode: 'explode' }, /mode must be one of/],
  ];
  for (const [request, message] of cases) {
    const r = await handleRequest(request);
    assert.equal(r.isValid, false);
    assert.match(r.error.message, /^invalid request: /);
    assert.match(r.error.message, message);
  }
});

test('the CLI reads a JSON request from stdin', () => {
  const request = JSON.stringify({ pattern: '(?<n>\\d+)', targetText: 'a1 b22', flavor: 'pcre2' });
  const stdout = execFileSync(process.execPath, ['src/cli.js', '--request', '-'], {
    cwd: new URL('..', import.meta.url),
    input: request,
    encoding: 'utf8',
  });
  const r = JSON.parse(stdout);
  assert.deepEqual(r.matches.map((m) => m.groups.n), ['1', '22']);
});
