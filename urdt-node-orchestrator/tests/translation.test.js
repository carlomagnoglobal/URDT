// Phase 4: translations between every pair of flavors, for each construct.
//
// The rule being tested: a translation is either faithful (the target engine
// matches exactly what the source engine matched), or it carries a warning
// that explains the difference, or it is refused with a reason. It must never
// silently match something different. Every claim is checked by running both
// real engines.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FLAVORS } from '../src/engines/common.js';
import { runAllFlavors, runEngine, translatePattern } from '../src/engines/index.js';

// Each construct is written in its own `source` flavor.
const CONSTRUCTS = [
  { name: 'named group and backreference', source: 'pcre2', pattern: '(?<w>ab)\\k<w>', targets: ['xababx', 'abba'] },
  { name: 'quote-style named group', source: 'pcre2', pattern: "(?'w'ab)\\k'w'", targets: ['abab'] },
  { name: 'Python named group', source: 'python', pattern: '(?P<w>ab)(?P=w)', targets: ['abab'] },
  { name: 'possessive quantifier', source: 'pcre2', pattern: 'a++b', targets: ['aaab', 'aaa'] },
  { name: 'atomic group', source: 'pcre2', pattern: '(?>a+)b', targets: ['aab'] },
  { name: '\\A', source: 'pcre2', pattern: '\\Aab', targets: ['ab', 'xab', 'x\nab'] },
  { name: '\\z', source: 'pcre2', pattern: 'ab\\z', targets: ['ab', 'ab\n', 'abx'] },
  { name: '\\Z', source: 'pcre2', pattern: 'ab\\Z', targets: ['ab', 'ab\n', 'ab\nx'] },
  { name: '$ allowing a final newline', source: 'pcre2', pattern: 'ab$', targets: ['ab', 'ab\n', 'ab\nx'] },
  { name: '$ at the true end', source: 'go', pattern: 'ab$', targets: ['ab', 'ab\n'] },
  { name: '^ at text start', source: 'pcre2', pattern: '^b', targets: ['b', 'a\nb'] },
  { name: "Ruby's line-based ^", source: 'ruby', pattern: '^b', targets: ['b', 'a\nb'] },
  { name: 'anchors under the m flag', source: 'pcre2', pattern: '^b$', flags: 'm', targets: ['a\nb\nc'] },
  { name: 'inline flag', source: 'pcre2', pattern: '(?i)ab', targets: ['AB'] },
  { name: 'scoped flag', source: 'pcre2', pattern: 'a(?i:b)c', targets: ['aBc', 'ABc'] },
  { name: 'inline s', source: 'pcre2', pattern: '(?s)a.b', targets: ['a\nb'] },
  { name: "Ruby's inline m (dot matches newline)", source: 'ruby', pattern: '(?m)a.b', targets: ['a\nb'] },
  { name: '. and line breaks', source: 'pcre2', pattern: 'a.b', targets: ['a\rb', 'a b', 'a\u0085b', 'a\nb'] },
  { name: 'ASCII \\d', source: 'javascript', pattern: '\\d+', targets: ['a٣1', '42'] },
  { name: 'Unicode \\d', source: 'python', pattern: '\\d+', targets: ['a٣1'] },
  { name: '\\w', source: 'pcre2', pattern: '\\w+', targets: ['éa_1'] },
  { name: '\\s', source: 'java', pattern: '\\s', targets: ['a b', 'a\u000bb'] },
  { name: 'ASCII POSIX class', source: 'go', pattern: '[[:alpha:]]+', targets: ['éab'] },
  { name: 'Unicode POSIX class', source: 'pcre2', pattern: '[[:alpha:]]+', targets: ['éab'] },
  { name: 'ASCII [:space:]', source: 'go', pattern: 'a[[:space:]]b', targets: ['a b', 'a\u3000b', 'a\u0085b', 'a\u00a0b'] },
  { name: 'Unicode [:space:]', source: 'pcre2', pattern: 'a[[:space:]]b', targets: ['a b', 'a\u3000b', 'a\u0085b', 'a\u00a0b'] },
  { name: 'Unicode property', source: 'pcre2', pattern: '\\p{Lu}+', targets: ['aÉBc'] },
  { name: 'mixed group numbering', source: 'pcre2', pattern: '(?<n>a)(b)\\2', targets: ['abb', 'aba'] },
  { name: 'comment group', source: 'pcre2', pattern: 'a(?#note)b', targets: ['ab'] },
  { name: '\\Q…\\E', source: 'pcre2', pattern: '\\Qa.b\\E', targets: ['a.b', 'axb'] },
  { name: 'lookbehind', source: 'pcre2', pattern: '(?<=a)b', targets: ['ab', 'cb'] },
  { name: '\\K', source: 'pcre2', pattern: 'a\\Kb', targets: ['ab'] },
  { name: 'conditional', source: 'pcre2', pattern: '(a)?(?(1)b|c)', targets: ['ab', 'c'] },
  // Phase 7: the gaps that used to pass through or be refused.
  { name: '\\h (horizontal space)', source: 'pcre2', pattern: 'a\\hb', targets: ['a b', 'a\tb', 'a\u00a0b', 'a\nb'] },
  { name: "Ruby's \\h (hex digit)", source: 'ruby', pattern: '\\h+', targets: ['xaF9g'] },
  { name: '\\v (vertical space)', source: 'pcre2', pattern: 'a\\vb', targets: ['a\nb', 'a\u000bb', 'a b'] },
  { name: '\\v (vertical tab)', source: 'python', pattern: 'a\\vb', targets: ['a\u000bb', 'a\nb'] },
  { name: '\\R', source: 'pcre2', pattern: 'a\\Rb', targets: ['a\r\nb', 'a\nb', 'a\rb', 'ab'] },
  { name: 'relative backreference', source: 'pcre2', pattern: '(a)(b)\\g{-1}', targets: ['abb', 'aba'] },
  { name: "Ruby's relative backreference", source: 'ruby', pattern: '(a)(b)\\k<-1>', targets: ['abb', 'aba'] },
  { name: 'assertion conditional', source: 'pcre2', pattern: '(?(?=a)ab|cd)', targets: ['ab', 'cd', 'ad'] },
  { name: 'recursion', source: 'pcre2', pattern: 'a(?R)?b', targets: ['aabb', 'ab', 'aab'] },
  { name: 'Ruby subroutine call', source: 'ruby', pattern: '(a|b\\g<1>c)', targets: ['bbacc', 'bac'] },
  { name: 'line anchors under m with other breaks', source: 'pcre2', pattern: '^b$', flags: 'm', targets: ['a\rb\rc', 'a\nb\nc', 'a\u2028b', 'b\n'] },
  { name: 'JavaScript line anchors under m', source: 'javascript', pattern: '^b$', flags: 'm', targets: ['a\rb\rc', 'a\u2028b\u2028'] },
  { name: 'Java line anchors under m', source: 'java', pattern: '^b$', flags: 'm', targets: ['a\r\nb\r\nc', 'a\u0085b'] },
  { name: '^ after a final line break', source: 'python', pattern: '^', flags: 'm', targets: ['a\n'] },
  // POSIX ERE (musl): its own syntax and leftmost-longest matching.
  { name: 'POSIX leftmost-longest', source: 'posix', pattern: '(a|ab)(c|bcd)', targets: ['abcd', 'xabcx'] },
  { name: 'POSIX longest alternative', source: 'posix', pattern: 'in|int|integer', targets: ['integer int'] },
  { name: 'POSIX bracket backslash', source: 'posix', pattern: '[\\d.]+', targets: ['a\\d.5'] },
  { name: 'POSIX ] first in a bracket', source: 'posix', pattern: '[]a-]+', targets: ['x]a-b'] },
  { name: "POSIX . without m", source: 'posix', pattern: 'a.b', targets: ['a\nb', 'axb'] },
  { name: 'POSIX m stops [^…] at a newline', source: 'posix', pattern: '[^x]+', flags: 'm', targets: ['ab\ncd'] },
  { name: 'POSIX classes', source: 'posix', pattern: '[[:digit:]]+[[:alpha:]]', targets: ['٣1é', '12a'] },
  { name: 'POSIX stacked quantifiers', source: 'posix', pattern: 'a+?b', targets: ['aab', 'b'] },
  { name: 'named groups into POSIX', source: 'pcre2', pattern: '(?<y>\\d{4})-(?:\\d\\d)', targets: ['in 2024-05'] },
  // C++ std::regex (libstdc++): ECMAScript grammar, wide strings in a UTF-8 locale.
  { name: 'named backreference into C++', source: 'pcre2', pattern: '(?<w>ab)x\\k<w>', targets: ['abxab', 'abxba'] },
  { name: 'dot matches newline into C++', source: 'pcre2', pattern: 'a.b', flags: 's', targets: ['a\nb', 'a\rb'] },
  { name: "C++'s \\s", source: 'cpp', pattern: 'a\\sb', targets: ['a b', 'a\u3000b', 'a\u00a0b', 'a\u0085b'] },
  { name: "C++'s Unicode \\w", source: 'cpp', pattern: '\\w+', targets: ['é_1 ٣'] },
  { name: 'C++ line anchors under m', source: 'cpp', pattern: '^b$', flags: 'm', targets: ['a\rb\rc', 'a\u2028b'] },
  // ICU (MySQL 8, Swift, R's stringi, Android): Unicode classes, Java's line rules.
  { name: 'ICU Unicode digits and POSIX digits', source: 'icu', pattern: '\\d+-[[:digit:]]+', targets: ['٢٠٢٥-١١ 2024-05'] },
  { name: 'ICU line anchors under m', source: 'icu', pattern: '^b$', flags: 'm', targets: ['a\r\nb\r\nc', 'a\u0085b', 'b\n'] },
  { name: 'ICU possessive and atomic', source: 'icu', pattern: '(?>a+)b|c++d', targets: ['aab ccd'] },
  // Emacs regex: \\( \\) \\| \\{ \\} are structure; ( ) | { } are text.
  { name: 'Emacs groups and alternation', source: 'emacs', pattern: '\\(ab\\|cd\\)\\{2\\}(x)', targets: ['abcd(x) abab(x)'] },
  { name: 'Emacs backreference', source: 'emacs', pattern: '\\([a-z]\\)\\1', targets: ['aa ab bb'] },
  { name: 'Emacs text anchors', source: 'emacs', pattern: "\\`a\\|b\\'", targets: ['ab', 'ba\nab'] },
  { name: "Emacs's line-based ^ and $", source: 'emacs', pattern: '^b$', targets: ['a\nb\nc', 'b\n'] },
  { name: "Emacs's \\w without _", source: 'emacs', pattern: '\\w+', targets: ['é_1 x'] },
  { name: 'Emacs whitespace syntax', source: 'emacs', pattern: 'a\\s-b', targets: ['a b', 'a\u000bb', 'a\u00a0b', 'a\nb'] },
  { name: 'Emacs word anchors', source: 'emacs', pattern: '\\<ab\\>', targets: ['ab cab ab_'] },
  { name: 'Emacs lazy quantifier', source: 'emacs', pattern: '<.+?>', targets: ['<a><b>'] },
];

async function run(flavor, pattern, flags, targets) {
  const out = [];
  for (const target of targets) {
    const r = await runEngine(flavor, { pattern, flags, target });
    if (!r.isValid) return { error: r.error.message };
    out.push(r.matches.map((m) => [m.value, m.index]));
  }
  return { matches: JSON.stringify(out) };
}

const tally = { faithful: 0, warned: 0, refused: 0 };

for (const c of CONSTRUCTS) {
  test(`every flavor pair: ${c.name}`, async () => {
    const flags = c.flags ?? '';
    for (const from of FLAVORS) {
      // Express the construct in `from` first; skip flavors that cannot.
      const inSource = from === c.source ? { ok: true, pattern: c.pattern, flags } : translatePattern(c.pattern, c.source, from, flags);
      if (!inSource.ok) continue;
      const expected = await run(from, inSource.pattern, inSource.flags, c.targets);
      assert.equal(expected.error, undefined, `${c.source}->${from} produced ${JSON.stringify(inSource.pattern)}, which ${from} rejects: ${expected.error}`);

      for (const to of FLAVORS) {
        if (to === from) continue;
        const t = translatePattern(inSource.pattern, from, to, inSource.flags);
        if (!t.ok) {
          assert.ok(t.error.length > 0, `${from}->${to} refused without a reason`);
          tally.refused += 1;
          continue;
        }
        const actual = await run(to, t.pattern, t.flags, c.targets);
        const label = `${from}->${to}: ${JSON.stringify(inSource.pattern)} became ${JSON.stringify(t.pattern)}`;
        assert.equal(actual.error, undefined, `${label}, which ${to} rejects: ${actual.error}`);
        if (actual.matches === expected.matches) {
          tally.faithful += 1;
        } else {
          assert.ok(t.warnings.length > 0, `${label} matches differently with no warning:\n  ${from}: ${expected.matches}\n  ${to}: ${actual.matches}`);
          tally.warned += 1;
        }
      }
    }
  });
}

// Spot checks that the rewrites the plan promised really happen, end to end.
const MUST_TRANSLATE = [
  ['possessive quantifier', 'pcre2', '.NET', '(?>a+)b'],
  ['\\A', 'pcre2', 'javascript', '^ab'],
  ['\\Z', 'pcre2', 'python', 'ab$'],
  ['\\Z', 'pcre2', 'javascript', 'ab(?=\\n?$)'],
  ['\\z', 'pcre2', 'python', 'ab\\Z'],
  ['quote-style named group', 'pcre2', 'javascript', '(?<w>ab)\\k<w>'],
  ['inline s', 'pcre2', 'ruby', '(?m)a.b'],
  ["Ruby's line-based ^", 'ruby', 'pcre2', '(?m:^)b'],
  ['^ at text start', 'pcre2', 'ruby', '\\Ab'],
  ['. and line breaks', 'pcre2', 'javascript', 'a[^\\n]b'],
  ['ASCII \\d', 'javascript', 'python', '[0-9]+'],
  ['Unicode \\d', 'python', 'java', '\\p{Nd}+'],
  ['ASCII POSIX class', 'go', 'javascript', '[a-zA-Z]+'],
  ['Unicode POSIX class', 'pcre2', 'java', '[\\p{L}]+'],
  ['mixed group numbering', 'pcre2', '.NET', '(?<n>a)(b)\\1'],
  ['comment group', 'pcre2', 'javascript', 'ab'],
  ['\\Q…\\E', 'pcre2', 'python', 'a\\.b'],
  ['\\h (horizontal space)', 'pcre2', 'python', 'a[\\t \u00A0\u1680\u180E\u2000-\u200A\u202F\u205F\u3000]b'],
  ["Ruby's \\h (hex digit)", 'ruby', 'pcre2', '[0-9A-Fa-f]+'],
  ['\\v (vertical tab)', 'python', 'pcre2', 'a\\x0Bb'],
  ['\\R', 'pcre2', 'python', 'a(?>\\r\\n|[\\n\\x0B\\f\\r\u0085\u2028\u2029])b'],
  ['relative backreference', 'pcre2', 'javascript', '(a)(b)\\2'],
  ["Ruby's relative backreference", 'ruby', 'java', '(a)(b)\\2'],
  ['assertion conditional', 'pcre2', '.NET', '(?(?=a)ab|cd)'],
  ['recursion', 'pcre2', 'ruby', 'a\\g<0>?b'],
  ['Ruby subroutine call', 'ruby', 'perl', '(a|b(?1)c)'],
  ['line anchors under m with other breaks', 'pcre2', 'javascript', '(?:(?<![\\s\\S])|(?<=[\\n])(?=[\\s\\S]))b(?:(?![\\s\\S])|(?=[\\n]))'],
  ['. and line breaks', 'pcre2', 'posix', 'a[^\n]b'],
  ['named groups into POSIX', 'pcre2', 'posix', '([[:digit:]]{4})-([[:digit:]][[:digit:]])'],
  ['POSIX bracket backslash', 'posix', 'pcre2', '[\\\\d.]+'],
  ["POSIX . without m", 'posix', 'javascript', 'a[\\s\\S]b'],
  ['POSIX m stops [^…] at a newline', 'posix', 'java', '[^x\\n]+'],
  ['POSIX stacked quantifiers', 'posix', 'pcre2', '(?:a+)?b'],
  ['named backreference into C++', 'pcre2', 'cpp', '(ab)x\\1'],
  ['dot matches newline into C++', 'pcre2', 'cpp', 'a[\\s\\S]b'],
  ['Emacs groups and alternation', 'emacs', 'pcre2', '(ab|cd){2}\\(x\\)'],
  ['Emacs backreference', 'emacs', 'java', '([a-z])\\1'],
  ["Emacs's \\w without _", 'emacs', 'pcre2', '[^\\W_]+'],
  ['named groups into POSIX', 'pcre2', 'emacs', '\\([[:digit:]]\\{4\\}\\)-\\(?:[[:digit:]][[:digit:]]\\)'],
];

const MUST_REFUSE = [
  ['possessive quantifier', 'pcre2', 'javascript'],
  ['$ allowing a final newline', 'pcre2', 'go'],
  ['lookbehind', 'pcre2', 'go'],
  ['\\K', 'pcre2', 'python'],
  ['inline flag', 'pcre2', 'javascript'],
  ['\\A', 'pcre2', 'javascript', 'm'],
  ['assertion conditional', 'pcre2', 'python'],
  ['recursion', 'pcre2', 'java'],
  ['lookbehind', 'pcre2', 'posix'],
  ['inline flag', 'pcre2', 'posix'],
  ['possessive quantifier', 'pcre2', 'posix'],
  ['lookbehind', 'pcre2', 'cpp'],
  ['inline flag', 'pcre2', 'cpp'],
  ['lookbehind', 'pcre2', 'emacs'],
  ['possessive quantifier', 'pcre2', 'emacs'],
];

test('the promised rewrites happen, and translate faithfully', async () => {
  for (const [name, from, to, expected] of MUST_TRANSLATE) {
    const c = CONSTRUCTS.find((x) => x.name === name);
    const t = translatePattern(c.pattern, from, to, c.flags ?? '');
    assert.equal(t.ok, true, `${name} ${from}->${to}: ${t.error}`);
    assert.equal(t.pattern, expected, `${name} ${from}->${to}`);
    const want = await run(from, c.pattern, c.flags ?? '', c.targets);
    const got = await run(to, t.pattern, t.flags, c.targets);
    assert.equal(got.matches, want.matches, `${name} ${from}->${to} matches the same text`);
  }
});

test('constructs with no equivalent are refused with a reason', () => {
  for (const [name, from, to, flags = ''] of MUST_REFUSE) {
    const c = CONSTRUCTS.find((x) => x.name === name);
    const t = translatePattern(c.pattern, from, to, flags);
    assert.equal(t.ok, false, `${name} ${from}->${to} should be refused`);
    assert.ok(t.error.length > 10, t.error);
  }
});

test('most flavor pairs translate faithfully', () => {
  // Printed so a reviewer can see the coverage this run achieved.
  console.log(`translation pairs: ${tally.faithful} faithful, ${tally.warned} warned, ${tally.refused} refused`);
  assert.ok(tally.faithful > tally.warned + tally.refused, JSON.stringify(tally));
});

// Escapes that some engines read differently inside brackets. Perl, for one,
// read a copied \u200B as "upper-case 200B" and matched ordinary letters.
test('class escapes keep their meaning on every flavor that can express them', async () => {
  const cases = [
    ['javascript', '[\\u200B-\\u200D\\u2060\\uFEFF]', 'a\u200bb\ufeffc2'],
    ['pcre2', '[\\x{1F300}-\\x{1FAFF}]', 'ok 🚀 fine 🎉'],
    ['pcre2', '[\\xA0\\x{3000}]', 'a\u00a0b\u3000c d'],
    ['pcre2', '[^\\x00-\\x7F]+', 'a “quote” ok'],
    ['pcre2', '\\p{Greek}+', 'pi π, sum Σ, αβγ'],
  ];
  for (const [source, pattern, target] of cases) {
    const { results } = await runAllFlavors({ pattern, source, target, timeoutMs: 2_000 });
    const expected = results.find((r) => r.flavor === source).matches.map((m) => m.value);
    assert.ok(expected.length, pattern);
    for (const r of results.filter((x) => !x.skipped)) {
      assert.deepEqual(r.isValid ? r.matches.map((m) => m.value) : r.error.message, expected, `${pattern} on ${r.flavor}`);
    }
  }
});

test('a lookbehind with alternatives of different widths keeps its meaning in python', async () => {
  for (const pattern of ['(?<=ab|c)x', '(?<!ab|c)x']) {
    const target = 'abx cx dx';
    const wanted = await runEngine('pcre2', { pattern, target });
    const translated = translatePattern(pattern, 'pcre2', 'python');
    const got = await runEngine('python', { pattern: translated.pattern, flags: translated.flags, target });
    assert.deepEqual(got.matches.map((m) => m.index), wanted.matches.map((m) => m.index), pattern);
  }
});

test('a word boundary keeps its Unicode meaning in java', async () => {
  const pattern = '\\b\\p{L}+\\b';
  const target = 'the café, naïve';
  const wanted = await runEngine('pcre2', { pattern, target });
  const translated = translatePattern(pattern, 'pcre2', 'java');
  const got = await runEngine('java', { pattern: translated.pattern, flags: translated.flags, target });
  assert.deepEqual(got.matches.map((m) => m.value), wanted.matches.map((m) => m.value));
});
