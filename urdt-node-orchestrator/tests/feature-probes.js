// One probe per syntax feature: the pattern, a target, and the matches a flavor
// must produce if it really supports the feature. Matching (not just compiling)
// matters: JavaScript, for example, accepts \A but reads it as a literal "A".
// Keys are the feature names the Rust core reports (snake_case).
//
// A flavor with its own syntax for a feature (Emacs writes groups as \\( \\))
// is probed in that spelling, under `dialects`, so the table records what it
// can express, not how it reads Perl's spelling.
export const PROBES = {
  lookahead: { pattern: 'a(?=b)', target: 'ab', expect: ['a'] },
  lookbehind: { pattern: '(?<=a)b', target: 'ab', expect: ['b'] },
  backreference: { pattern: '(a)\\1', target: 'aa', expect: ['aa'], dialects: { emacs: '\\(a\\)\\1' } },
  named_group_angle: { pattern: '(?<n>a)', target: 'a', expect: ['a'] },
  named_group_python: { pattern: '(?P<n>a)', target: 'a', expect: ['a'] },
  named_group_quote: { pattern: "(?'n'a)", target: 'a', expect: ['a'] },
  named_backreference: { pattern: '(?<n>a)\\k<n>', target: 'aa', expect: ['aa'] },
  python_named_backreference: { pattern: '(?P<n>a)(?P=n)', target: 'aa', expect: ['aa'] },
  // Atomic: "aaa" has no match because the group never gives an "a" back. A
  // literal reading of the text matches nothing either, so "aab" must match too.
  atomic_group: { pattern: '(?>a+)b|(?>a+)a', target: 'aaa aab', expect: ['aab'] },
  possessive_quantifier: { pattern: 'a++a', target: 'aaa', expect: [] },
  conditional: { pattern: '(a)?(?(1)b|c)', target: 'ab', expect: ['ab'] },
  keep_out: { pattern: 'a\\Kb', target: 'ab', expect: ['b'] },
  inline_flags: { pattern: '(?i)a', target: 'A', expect: ['A'] },
  scoped_flags: { pattern: '(?i:a)b', target: 'Ab', expect: ['Ab'] },
  start_of_text: { pattern: '\\Aa', target: 'a', expect: ['a'], dialects: { emacs: '\\`a' } },
  end_of_text: { pattern: 'a\\z', target: 'a', expect: ['a'], dialects: { emacs: "a\\'" } },
  end_of_text_before_newline: { pattern: 'a\\Z', target: 'a\n', expect: ['a'] },
  unicode_property: { pattern: '\\p{L}', target: 'é', expect: ['é'] },
  recursion: { pattern: 'a(?R)?b', target: 'aabb', expect: ['aabb'] },
  continue_anchor: { pattern: '\\Ga', target: 'ab', expect: ['a'] },
  comment_group: { pattern: 'a(?#note)b', target: 'ab', expect: ['ab'] },
  quote_meta: { pattern: '\\Qa.b\\E', target: 'a.b', expect: ['a.b'] },
  posix_class: { pattern: '[[:alpha:]]+', target: 'ab', expect: ['ab'] },
  horizontal_space: { pattern: '\\h', target: ' \t\u00a0ag', expect: [' ', '\t', '\u00a0'] },
  vertical_space: { pattern: '\\v', target: '\u000b\nv', expect: ['\u000b', '\n'] },
  linebreak: { pattern: '\\R', target: 'x\r\ny\nz', expect: ['\r\n', '\n'] },
  relative_backreference: { pattern: '(a)\\g{-1}', target: 'aa', expect: ['aa'] },
  ruby_relative_backreference: { pattern: '(a)\\k<-1>', target: 'aa', expect: ['aa'] },
  assertion_conditional: { pattern: '(?(?=a)ab|cd)', target: 'ab cd', expect: ['ab', 'cd'] },
  oniguruma_subroutine: { pattern: '(a|b\\g<1>c)', target: 'bbacc', expect: ['bbacc'] },
};
