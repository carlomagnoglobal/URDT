// Every example must do what it says on its own flavor's engine, and
// support.json must match what the other engines do today.
import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { EXAMPLE_CATEGORIES, USES, getExample, listExamples } from '../src/examples/index.js';
import { FLAVORS, FLAG_SUPPORT } from '../src/engines/common.js';
import { runEngine } from '../src/engines/index.js';
import { stopHelpers } from '../src/engines/subprocess.js';
import { measureExamples } from '../scripts/example-support.js';

after(() => stopHelpers());
const all = listExamples();

test('examples are complete, with unique ids', () => {
  assert.equal(new Set(all.map((e) => e.id)).size, all.length);
  for (const e of all) {
    for (const key of ['id', 'title', 'pattern', 'text', 'note']) assert.ok(e[key], `${e.id}: ${key}`);
    assert.ok(USES.includes(e.use), `${e.id}: use`);
    assert.ok(FLAVORS.includes(e.flavor), `${e.id}: flavor`);
    for (const f of e.flags) assert.ok(FLAG_SUPPORT[e.flavor].has(f), `${e.id}: flag ${f}`);
    assert.ok(e.matches.length, `${e.id}: matches`);
  }
});

test('each example gives its expected matches on its own flavor', async () => {
  const wrong = [];
  for (const e of all) {
    const r = await runEngine(e.flavor, { pattern: e.pattern, flags: e.flags, target: e.text, timeoutMs: 2_000 });
    const got = r.isValid ? r.matches.map((m) => m.value) : r.error.message;
    if (JSON.stringify(got) !== JSON.stringify(e.matches)) wrong.push({ id: e.id, got });
  }
  assert.deepEqual(wrong, []);
});

test('support.json matches the engines (node scripts/measure-examples.js)', async () => {
  const recorded = JSON.parse(readFileSync(new URL('../src/examples/support.json', import.meta.url), 'utf8'));
  assert.deepEqual(await measureExamples(), recorded);
});

test('filters by category, use and search words', () => {
  assert.equal(EXAMPLE_CATEGORIES.length, 12);
  assert.ok(all.length >= 180);
  assert.ok(listExamples({ category: 'logs', use: 'extract' }).every((e) => e.category === 'logs' && e.use === 'extract'));
  assert.ok(listExamples({ search: 'iso date' }).some((e) => e.id === 'date-iso'));
  assert.equal(getExample('nope'), null);
});
