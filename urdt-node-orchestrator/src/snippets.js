// "Copy as code": a ready-to-paste snippet that runs `pattern` with `flags` in
// each flavor's own language, the way URDT's engine for that flavor runs it.
// The hard part is the string literal: every language escapes differently, and
// a regex is full of backslashes and quotes. Each snippet finds every match in
// a variable named `text`.
//
// Pure module with no Node imports: the playground page loads this same file.

const has = (flags, f) => flags.includes(f);

/** A JSON string is a valid string literal in JS, Python, Java, Go and C-family code. */
const json = (s) => JSON.stringify(s);

/** `s` inside single quotes where only \ and ' are escapes (PHP, Ruby). */
const singleQuoted = (s) => `'${s.replace(/\\/g, '\\\\').replace(/'/g, "\\'")}'`;

/** Escape unescaped `delimiter` characters in a regex literal body. */
function escapeDelimiter(pattern, delimiter) {
  let out = '';
  for (let i = 0; i < pattern.length; i++) {
    const c = pattern[i];
    if (c === '\\') {
      out += c + (pattern[i + 1] ?? '');
      i++;
    } else {
      out += c === delimiter ? `\\${c}` : c;
    }
  }
  return out;
}

/** Characters a single-line regex literal cannot hold as themselves. */
const lineBreaks = /[\n\r\u2028\u2029]/;

function javascript(pattern, flags) {
  const all = `g${flags}`;
  const regex = lineBreaks.test(pattern) ? `new RegExp(${json(pattern)}, '${all}')` : `/${escapeDelimiter(pattern, '/') || '(?:)'}/${all}`;
  return `const regex = ${regex};\nconst matches = [...text.matchAll(regex)].map((m) => m[0]);`;
}

function php(pattern, flags) {
  // u turns on UTF-8 and Unicode properties, as URDT's PCRE2 does (UTF + UCP).
  const mods = `${['i', 'm', 's', 'x'].filter((f) => has(flags, f)).join('')}u`;
  return `preg_match_all(${singleQuoted(`~${escapeDelimiter(pattern, '~')}~${mods}`)}, $text, $matches);\n$all = $matches[0];`;
}

function perl(pattern, flags) {
  // m'…' does not interpolate $ or @, so the pattern is taken as written.
  const mods = ['i', 'm', 's', 'x'].filter((f) => has(flags, f)).join('');
  return `use utf8;\nmy @matches;\npush @matches, $& while $text =~ m'${escapeDelimiter(pattern, "'")}'g${mods};`;
}

function python(pattern, flags) {
  const names = { i: 're.IGNORECASE', m: 're.MULTILINE', s: 're.DOTALL', x: 're.VERBOSE' };
  const options = Object.keys(names).filter((f) => has(flags, f)).map((f) => names[f]);
  // A raw string reads best, but cannot hold a quote, a line break or a trailing backslash.
  const raw = !/["\n\r]/.test(pattern) && !/(^|[^\\])(\\\\)*\\$/.test(pattern);
  const literal = raw ? `r"${pattern}"` : json(pattern);
  const args = options.length ? `${literal}, ${options.join(' | ')}` : literal;
  return `import re\n\nregex = re.compile(${args})\nmatches = [m.group(0) for m in regex.finditer(text)]`;
}

function csharp(pattern, flags) {
  const names = { i: 'IgnoreCase', m: 'Multiline', s: 'Singleline', x: 'IgnorePatternWhitespace' };
  const options = ['CultureInvariant', ...Object.keys(names).filter((f) => has(flags, f)).map((f) => names[f])];
  return `using System.Linq;\nusing System.Text.RegularExpressions;\n\nvar regex = new Regex(@"${pattern.replace(/"/g, '""')}", ${options.map((o) => `RegexOptions.${o}`).join(' | ')});\nvar matches = regex.Matches(text).Select(m => m.Value).ToList();`;
}

function java(pattern, flags) {
  const names = { i: 'Pattern.CASE_INSENSITIVE | Pattern.UNICODE_CASE', m: 'Pattern.MULTILINE', s: 'Pattern.DOTALL', x: 'Pattern.COMMENTS' };
  const options = Object.keys(names).filter((f) => has(flags, f)).map((f) => names[f]);
  const args = options.length ? `${json(pattern)}, ${options.join(' | ')}` : json(pattern);
  return `import java.util.*;\nimport java.util.regex.*;\n\nPattern regex = Pattern.compile(${args});\nList<String> matches = regex.matcher(text).results().map(MatchResult::group).toList();`;
}

function ruby(pattern, flags) {
  // URDT's s is Ruby's MULTILINE (dot matches newline); Ruby's ^ and $ are always line-based.
  const names = { i: 'Regexp::IGNORECASE', s: 'Regexp::MULTILINE', x: 'Regexp::EXTENDED' };
  const options = Object.keys(names).filter((f) => has(flags, f)).map((f) => names[f]);
  const args = options.length ? `${singleQuoted(pattern)}, ${options.join(' | ')}` : singleQuoted(pattern);
  return `regex = Regexp.new(${args})\nmatches = text.to_enum(:scan, regex).map { Regexp.last_match[0] }`;
}

function go(pattern, flags) {
  const inline = ['i', 'm', 's'].filter((f) => has(flags, f)).join('');
  const source = inline ? `(?${inline})${pattern}` : pattern;
  const literal = source.includes('`') ? json(source) : `\`${source}\``;
  return `import "regexp"\n\nregex := regexp.MustCompile(${literal})\nmatches := regex.FindAllString(text, -1)`;
}

function rust(pattern, flags) {
  const inline = ['i', 'm', 's', 'x'].filter((f) => has(flags, f)).join('');
  const source = inline ? `(?${inline})${pattern}` : pattern;
  // r#"…"# needs one more # than any "### run inside it.
  const hashes = '#'.repeat(Math.max(0, ...[...source.matchAll(/"(#*)/g)].map((m) => m[1].length + 1)));
  return `use regex::Regex;\n\nlet regex = Regex::new(r${hashes}"${source}"${hashes}).unwrap();\nlet matches: Vec<&str> = regex.find_iter(&text).map(|m| m.as_str()).collect();`;
}

function posix(pattern, flags) {
  const shell = `'${pattern.replace(/'/g, `'\\''`)}'`;
  const options = has(flags, 'i') ? '-Eoi' : '-Eo';
  const note = has(flags, 'm')
    ? '# grep reads text line by line, like the m flag (REG_NEWLINE).'
    : '# grep reads text line by line, as if with the m flag; URDT ran it on the whole text.';
  const multiline = /[\n]/.test(pattern) ? '\n# The pattern contains a newline, which grep treats as two patterns.' : '';
  return `${note}${multiline}\ngrep ${options} ${shell} file.txt`;
}

function cpp(pattern, flags) {
  const options = ['std::regex::ECMAScript'];
  if (has(flags, 'i')) options.push('std::regex::icase');
  if (has(flags, 'm')) options.push('std::regex::multiline');
  let tag = 're';
  while (pattern.includes(`)${tag}"`)) tag += 'x';
  return `#include <regex>\n#include <string>\n#include <vector>\n\n// Wide strings in a UTF-8 locale, as URDT runs it: std::setlocale(LC_ALL, "C.UTF-8").\nstd::wregex regex(LR"${tag}(${pattern})${tag}", ${options.join(' | ')});\nstd::vector<std::wstring> matches;\nfor (std::wsregex_iterator it(text.begin(), text.end(), regex), end; it != end; ++it) matches.push_back(it->str());`;
}

function swift(pattern, flags) {
  const names = { i: '.caseInsensitive', m: '.anchorsMatchLines', s: '.dotMatchesLineSeparators', x: '.allowCommentsAndWhitespace' };
  const options = Object.keys(names).filter((f) => has(flags, f)).map((f) => names[f]);
  // #"…"# needs one more # than any "# run inside it; line breaks become \#n escapes.
  const longest = Math.max(0, ...[...pattern.matchAll(/"(#+)/g)].map((m) => m[1].length));
  const hashes = '#'.repeat(longest + 1);
  const body = pattern.replace(/\n/g, `\\${hashes}n`).replace(/\r/g, `\\${hashes}r`);
  return `import Foundation\n\n// ICU regex, as in NSRegularExpression (and MySQL 8, R's stringi, Android).\nlet regex = try NSRegularExpression(pattern: ${hashes}"${body}"${hashes}, options: [${options.join(', ')}])\nlet matches = regex.matches(in: text, range: NSRange(text.startIndex..., in: text))\n    .map { String(text[Range($0.range, in: text)!]) }`;
}

function emacsLisp(pattern, flags) {
  // A Lisp string: only \ and " are escaped. The regex itself keeps its own
  // backslashes, so \( becomes "\\(" in the source, as Emacs users write it.
  const literal = `"${pattern.replace(/\\/g, '\\\\').replace(/"/g, '\\"')}"`;
  return `;; Classes such as \\w follow the syntax table; URDT uses the standard one.
(setq matches
      (with-syntax-table (standard-syntax-table)
        (let ((case-fold-search ${flags.includes('i') ? 't' : 'nil'})
              (start 0)
              (found nil))
          (while (and (<= start (length text)) (string-match ${literal} text start))
            (push (match-string 0 text) found)
            (setq start (if (= (match-end 0) (match-beginning 0)) (1+ (match-end 0)) (match-end 0))))
          (nreverse found))))`;
}

const SNIPPETS = {
  javascript: { language: 'JavaScript', make: javascript },
  pcre2: { language: 'PHP', make: php },
  perl: { language: 'Perl', make: perl },
  python: { language: 'Python', make: python },
  '.NET': { language: 'C#', make: csharp },
  java: { language: 'Java', make: java },
  ruby: { language: 'Ruby', make: ruby },
  go: { language: 'Go', make: go },
  rust: { language: 'Rust', make: rust },
  posix: { language: 'Shell (grep -E)', make: posix },
  cpp: { language: 'C++', make: cpp },
  icu: { language: 'Swift', make: swift },
  emacs: { language: 'Emacs Lisp', make: emacsLisp },
};

/**
 * A snippet that finds every match of `pattern` in `text`, written for
 * `flavor`'s language: `{ language, code }`, or null for an unknown flavor.
 */
export function codeSnippet(flavor, pattern, flags = '') {
  const entry = SNIPPETS[flavor];
  return entry ? { language: entry.language, code: entry.make(pattern, flags) } : null;
}
