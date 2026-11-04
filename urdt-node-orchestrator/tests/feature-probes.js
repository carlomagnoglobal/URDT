// One probe per syntax feature: the pattern, a target, and the matches a flavor
// must produce if it really supports the feature. Matching (not just compiling)
// matters: JavaScript, for example, accepts \A but reads it as a literal "A".
// Keys are the feature names the Rust core reports (snake_case).
export const PROBES = {
  lookahead: { pattern: 'a(?=b)', target: 'ab', expect: ['a'] },
  lookbehind: { pattern: '(?<=a)b', target: 'ab', expect: ['b'] },
  backreference: { pattern: '(a)\\1', target: 'aa', expect: ['aa'] },
  named_group_angle: { pattern: '(?<n>a)', target: 'a', expect: ['a'] },
  named_group_python: { pattern: '(?P<n>a)', target: 'a', expect: ['a'] },
  named_group_quote: { pattern: "(?'n'a)", target: 'a', expect: ['a'] },
  named_backreference: { pattern: '(?<n>a)\\k<n>', target: 'aa', expect: ['aa'] },
  python_named_backreference: { pattern: '(?P<n>a)(?P=n)', target: 'aa', expect: ['aa'] },
  atomic_group: { pattern: '(?>a+)a', target: 'aaa', expect: [] },
  possessive_quantifier: { pattern: 'a++a', target: 'aaa', expect: [] },
  conditional: { pattern: '(a)?(?(1)b|c)', target: 'ab', expect: ['ab'] },
  keep_out: { pattern: 'a\\Kb', target: 'ab', expect: ['b'] },
  inline_flags: { pattern: '(?i)a', target: 'A', expect: ['A'] },
  scoped_flags: { pattern: '(?i:a)b', target: 'Ab', expect: ['Ab'] },
  start_of_text: { pattern: '\\Aa', target: 'a', expect: ['a'] },
  end_of_text: { pattern: 'a\\z', target: 'a', expect: ['a'] },
  end_of_text_before_newline: { pattern: 'a\\Z', target: 'a\n', expect: ['a'] },
  unicode_property: { pattern: '\\p{L}', target: 'é', expect: ['é'] },
  recursion: { pattern: 'a(?R)?b', target: 'aabb', expect: ['aabb'] },
  continue_anchor: { pattern: '\\Ga', target: 'ab', expect: ['a'] },
  comment_group: { pattern: 'a(?#note)b', target: 'ab', expect: ['ab'] },
  quote_meta: { pattern: '\\Qa.b\\E', target: 'a.b', expect: ['a.b'] },
  posix_class: { pattern: '[[:alpha:]]+', target: 'ab', expect: ['ab'] },
};
