// Golden tests for the semantics table: every value is re-measured on the real
// engine for every flavor, so the translator's rules cannot drift from reality.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FLAVORS, FLAG_SUPPORT } from '../src/engines/common.js';
import { runEngine } from '../src/engines/index.js';
import { semantics_table, feature_support } from '../native/urdt-wasm/urdt_core_rs.js';

const table = JSON.parse(semantics_table());
const features = JSON.parse(feature_support()).features;
// Emacs has no \\d or \\s; its own spellings mean the same here.
const DIALECT = { emacs: { '\\d': '[[:digit:]]', '\\s': '\\s-', 'a|ab': 'a\\|ab' } };
const matches = async (flavor, written, target) => {
  const pattern = DIALECT[flavor]?.[written] ?? written;
  const r = await runEngine(flavor, { pattern, target });
  assert.equal(r.isValid, true, `${flavor} ${pattern}: ${r.error?.message}`);
  return r.matches.length > 0;
};

test('the table covers every flavor', () => {
  assert.deepEqual(Object.keys(table).sort(), [...FLAVORS].sort());
});

test("the core's runtime flags agree with the orchestrator's flag table", () => {
  for (const flavor of FLAVORS) {
    assert.equal(table[flavor].runtime_flags, [...FLAG_SUPPORT[flavor]].sort().join(''), flavor);
  }
});

for (const flavor of FLAVORS) {
  test(`semantics table matches the real ${flavor} engine`, async () => {
    const s = table[flavor];

    assert.equal(await matches(flavor, 'a$', 'a\n'), s.dollar_before_final_newline, '$ before a final newline');
    assert.equal(await matches(flavor, '^b', 'a\nb'), s.anchors_always_multiline, '^ after a newline without m');
    assert.equal(await matches(flavor, '\\d', '٣'), s.unicode_digit, '\\d on an Arabic-Indic digit');
    assert.equal(await matches(flavor, '\\w', 'é'), s.unicode_word, '\\w on é');
    assert.equal(await matches(flavor, '\\w', '_'), s.word_has_underscore, '\\w on _');

    // \s: Unicode, JavaScript's own set, or a listed ASCII set.
    const nbsp = await matches(flavor, '\\s', ' ');
    const nel = await matches(flavor, '\\s', '\u0085');
    // U+3000 (ideographic space) separates the ASCII-only sets from every other one.
    assert.equal(await matches(flavor, '\\s', '\u3000'), typeof s.space === 'string', '\\s on U+3000');
    if (s.space === 'unicode') {
      assert.deepEqual([nbsp, nel], [true, true], '\\s is Unicode');
    } else if (s.space === 'javascript') {
      assert.deepEqual([nbsp, nel], [true, false], '\\s is JavaScript\'s set');
    } else if (s.space === 'posix') {
      assert.deepEqual([nbsp, nel], [false, true], "\\s is musl's set");
    } else if (s.space === 'emacs') {
      assert.deepEqual([nbsp, nel], [true, false], "\\s is Emacs's whitespace syntax");
      assert.equal(await matches(flavor, '\\s', '\u000b'), false, 'no vertical tab');
    } else if (s.space === 'glibc') {
      assert.deepEqual([nbsp, nel], [false, false], "\\s is glibc's set");
    } else {
      assert.deepEqual([nbsp, nel], [false, false], '\\s is ASCII');
      for (const c of '\t\n\u000b\f\r ') {
        assert.equal(await matches(flavor, '\\s', c), s.space.ascii.includes(c), `\\s on U+${c.codePointAt(0).toString(16)}`);
      }
    }

    for (const c of '\n\r\u0085  ') {
      assert.equal(await matches(flavor, '.', c), !s.dot_excludes.includes(c), `. on U+${c.codePointAt(0).toString(16)}`);
    }

    // POSIX's REG_NEWLINE: m also stops . and [^…] at a newline, and nothing else.
    if (s.newline_flag_restricts) {
      const underM = async (pattern, target) => (await runEngine(flavor, { pattern, flags: 'm', target })).matches.length > 0;
      assert.equal(await underM('.', '\n'), false, '. under m on a newline');
      assert.equal(await underM('[^a]', '\n'), false, '[^a] under m on a newline');
      assert.equal(await underM('.', '\r'), true, '. under m on a carriage return');
    }
    // Leftmost-longest: a|ab on "ab" is "ab" in POSIX, "a" in every backtracking flavor.
    // (Go and Rust are not backtracking, but take the leftmost-first match too.)
    const alternation = await runEngine(flavor, { pattern: DIALECT[flavor]?.['a|ab'] ?? 'a|ab', target: 'ab' });
    assert.equal(alternation.matches[0].value === 'ab', s.leftmost_longest, 'a|ab picks the longest');

    // Under m (Ruby's and Emacs's ^ and $ are always line-based; they take no m flag): what ends a line.
    const m = s.runtime_flags.includes('m') ? 'm' : '';
    const positions = async (pattern, target) => {
      const r = await runEngine(flavor, { pattern, flags: m, target });
      assert.equal(r.isValid, true, `${flavor} ${pattern}: ${r.error?.message}`);
      return r.matches.map((x) => x.index);
    };
    for (const c of ['\r', '\u0085', ' ', ' ']) {
      const breaks = (await positions('^b', `a${c}b`)).length > 0;
      assert.equal(breaks, s.line_breaks.includes(c), `^ under m after U+${c.codePointAt(0).toString(16)}`);
    }
    // Java counts \r\n as one break: its $ matches before the \r, never between.
    if (s.line_breaks.includes('\r')) {
      const dollars = await positions('$', 'a\r\nb');
      assert.equal(!dollars.includes(2), s.crlf_single_break, '$ between \\r and \\n');
    }
    assert.equal((await positions('^', 'a\n')).includes(2), s.caret_after_final_break, '^ after a final line break');

    if (features.posix_class[flavor] === 'supported') {
      assert.equal(await matches(flavor, '[[:alpha:]]', 'é'), s.posix_unicode, '[[:alpha:]] on é');
    }

    // Group numbering, where the flavor has angle-bracket named groups and backreferences.
    if (features.named_group_angle[flavor] === 'supported' && features.backreference[flavor] === 'supported') {
      const r = await runEngine(flavor, { pattern: '(?<n>a)(b)\\2', target: 'aba' });
      if (s.named_groups_disable_numbered) {
        assert.equal(r.isValid, false, 'numbered references are rejected alongside named groups');
      } else {
        assert.equal(r.matches.length > 0, s.unnamed_groups_numbered_first, '\\2 means the named group');
      }
    }
  });
}
