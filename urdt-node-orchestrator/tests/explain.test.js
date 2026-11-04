// Phase 5: explanations. Ten representative patterns are rendered and compared
// with reviewed golden files in tests/golden/explain/. To accept a deliberate
// change, run with UPDATE_GOLDEN=1, then review the diff before committing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { explainPattern, renderExplanation } from '../src/explain.js';
import { handleRequest } from '../src/request.js';

const GOLDEN = new URL('./golden/explain/', import.meta.url);

const CASES = [
  ['01-date', '(?<y>\\d{4})-(?<m>\\d{2})-(?<d>\\d{2})', 'pcre2'],
  ['02-comment-lines', '^\\s*#.*$', 'python', 'm'],
  ['03-colour', '(?i)colou?r', 'python'],
  ['04-email-ish', '\\b[\\w.+-]+@[\\w-]+\\.[a-z]{2,}\\b', 'javascript'],
  ['05-price-lookbehind', '(?<=\\$)\\d+(?:\\.\\d\\d)?', 'pcre2'],
  ['06-lazy-alternation', '(cat|dog)*?s', 'java'],
  ['07-atomic-possessive', '(?>\\d+)\\D|a++\\Z', 'pcre2'],
  ['08-quoted-string', '(["\'])(?:(?!\\1).)*\\1', 'perl'],
  ['09-unicode-class', '[^\\p{L}\\s]+', '.NET'],
  ['10-ruby-anchors', '(?<w>\\w+)(x)?^$', 'ruby'],
];

for (const [name, pattern, flavor, flags = ''] of CASES) {
  test(`explanation golden: ${name}`, () => {
    const rendered = `${renderExplanation(explainPattern(pattern, flavor, flags))}\n`;
    const file = new URL(`${name}.txt`, GOLDEN);
    if (process.env.UPDATE_GOLDEN || !existsSync(file)) writeFileSync(file, rendered);
    assert.equal(rendered, readFileSync(file, 'utf8'), `${name}: rendered explanation differs from the reviewed golden file`);
  });
}

test('every node has a description, and its text is exactly its span of the pattern', () => {
  const units = (s) => s.length; // UTF-16, like the spans
  for (const [, pattern, flavor, flags = ''] of [...CASES, ['emoji', '😀(a|é)+', 'pcre2']]) {
    const e = explainPattern(pattern, flavor, flags);
    assert.equal(e.ok, true, pattern);
    const walk = (nodes) => nodes.forEach((n) => {
      assert.ok(n.description.length > 0, `${pattern}: empty description for ${n.text}`);
      assert.equal(pattern.slice(n.span[0], n.span[1]), n.text, `${pattern}: span ${n.span}`);
      assert.ok(n.span[1] <= units(pattern));
      walk(n.children ?? []);
    });
    walk(e.parts);
  }
});

test('descriptions follow the chosen flavor', () => {
  const describe = (pattern, flavor) => explainPattern(pattern, flavor).parts.at(-1).description;
  assert.equal(describe('a$', 'go'), 'the very end of the text');
  assert.equal(describe('a$', 'java'), 'the end of the text, or just before a final newline');
  assert.equal(describe('\\d', 'javascript'), 'a digit (0-9)');
  assert.equal(describe('\\d', 'python'), 'a digit (any script)');
});

test('an invalid pattern is reported, not explained', () => {
  const e = explainPattern('a(', 'go');
  assert.equal(e.ok, false);
  assert.equal(e.error.index, 1);
  assert.match(renderExplanation(e), /^cannot explain: /);
});

test('requests can ask for an explanation', async () => {
  const r = await handleRequest({ mode: 'explain', pattern: '(?<=a)b', flavor: 'pcre2' });
  assert.equal(r.ok, true);
  assert.match(r.text, /preceded by/);
  assert.match(r.text, /not supported in go, rust/);
});

test('the CLI prints explanations, and --verbose keeps stdout as JSON', () => {
  const cwd = new URL('..', import.meta.url);
  const explained = execFileSync(process.execPath, ['src/cli.js', '-p', 'a+', '-F', 'go', '--explain'], { cwd, encoding: 'utf8' });
  assert.match(explained, /the character "a", one or more times/);

  const out = execFileSync(process.execPath, ['src/cli.js', '-p', 'b+', '-t', 'abb', '-F', 'go', '--verbose'], {
    cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'],
  });
  assert.equal(JSON.parse(out).matches[0].value, 'bb');
});
