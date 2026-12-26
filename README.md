# URDT — Universal Regex Designer & Tester

[![CI](https://github.com/carlomagnoglobal/URDT/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/carlomagnoglobal/URDT/actions/workflows/ci.yml)
[![Docker image](https://github.com/carlomagnoglobal/URDT/actions/workflows/docker-publish.yml/badge.svg?branch=main)](https://github.com/carlomagnoglobal/URDT/actions/workflows/docker-publish.yml)
[![Docker pulls](https://img.shields.io/docker/pulls/carlomagnoglobal/urdt?logo=docker&logoColor=white)](https://hub.docker.com/r/carlomagnoglobal/urdt)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

**Built with**

![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)
![WebAssembly](https://img.shields.io/badge/WebAssembly-654FF0?logo=webassembly&logoColor=white)
![JavaScript](https://img.shields.io/badge/JavaScript-F7DF1E?logo=javascript&logoColor=black)
![Node.js 20+](https://img.shields.io/badge/Node.js-20%2B-5FA04E?logo=nodedotjs&logoColor=white)
![SQLite](https://img.shields.io/badge/SQLite-003B57?logo=sqlite&logoColor=white)
![Docker](https://img.shields.io/badge/Docker-2496ED?logo=docker&logoColor=white)
![GitHub Actions](https://img.shields.io/badge/GitHub_Actions-2088FF?logo=githubactions&logoColor=white)

**Regex engines** (plus JavaScript and Rust)

![PCRE2](https://img.shields.io/badge/PCRE2-4B5563)
![Perl](https://img.shields.io/badge/Perl-0073A1?logo=perl&logoColor=white)
![Python](https://img.shields.io/badge/Python-3776AB?logo=python&logoColor=white)
![.NET](https://img.shields.io/badge/.NET-512BD4?logo=dotnet&logoColor=white)
![Java](https://img.shields.io/badge/Java-437291?logo=openjdk&logoColor=white)
![Ruby](https://img.shields.io/badge/Ruby-CC342D?logo=ruby&logoColor=white)
![Go](https://img.shields.io/badge/Go-00ADD8?logo=go&logoColor=white)
![C++](https://img.shields.io/badge/C%2B%2B-00599C?logo=cplusplus&logoColor=white)
![ICU](https://img.shields.io/badge/ICU-5455FE?logo=unicode&logoColor=white)
![POSIX ERE](https://img.shields.io/badge/POSIX_ERE-4EAA25?logo=gnubash&logoColor=white)
![Emacs](https://img.shields.io/badge/Emacs-7F5AB6?logo=gnuemacs&logoColor=white)

Write a regular expression once and test it on the real engines of thirteen
flavors. URDT runs each pattern natively, returns one result shape for every
flavor, and reports where the flavors disagree.

```bash
node urdt-node-orchestrator/src/cli.js -p '(?<y>\d{4})-(?<m>\d{2})' -t 'Released 2024-05' -F all
node urdt-node-orchestrator/src/cli.js serve      # the playground: http://127.0.0.1:4870/
```

## Playground

`urdt serve` opens a local web page for designing a pattern. Type it once, in
the syntax of the flavor you write in, and every flavor updates as you type:

- **Side by side:** each flavor shows its translated pattern, the rewrites and
  warnings, its matches highlighted in the text, named groups, and timing.
  Each one is marked *same* or *differs* against the source flavor.
- **Errors:** an invalid pattern shows the engine's message and a caret at the
  position. A flavor that can't express the pattern says why.
- **Explain tab:** a plain-language breakdown. Hover a part to mark it in the
  pattern.
- **Copy as code:** each flavor's card copies a ready-to-paste snippet in its
  language, with the translated pattern, its flags and the string escaping
  done right. Languages: JavaScript, PHP (PCRE2), Perl, Python, C#, Java, Ruby,
  Go, Rust, `grep -E` (POSIX), C++, Swift (ICU) and Emacs Lisp.
- **Shareable:** the address bar keeps the pattern, flags and text.

![The URDT playground: one PCRE2 pattern run on every flavor](docs/playground.png)

It runs on 127.0.0.1 only and has no dependencies. It rejects requests from
other websites: other `Host` headers and non-JSON posts. Use `--port <n>` to
change the port.

## Examples

420 original patterns in 20 categories: everyday basics,
passwords and form input, names and addresses, HTML and Markdown, SQL, DevOps,
social media and chat, colors and CSS, dates and times, numbers and money,
identifiers, web and network, email and phone, files and paths, logs, source
code, text cleanup, data formats, security scanning and Unicode. Each has a use
(`validate`, `extract`, `find` or `split`), sample text, expected matches and a
note on what it does not cover.

In the playground, open **Examples** and click one to load it. From the CLI:

```bash
urdt examples --category logs --use extract   # or --search timestamp
urdt examples log-access -F all               # run one on every flavor
```

The JSON files in `src/examples/` are the shipped examples. Set
`URDT_EXAMPLES_DB` to a SQLite file (the Docker image does) and they are kept
there, and the playground gets a menu under **Examples** to add, edit, delete and
restore them. Shipped examples follow the JSON files on upgrade; your own and
your edits are kept. Without the variable, as in the npm package, the examples
are read-only. There is no login: anyone who can open the playground can change
them.

Every example is tested on its own flavor's engine. Not all of them work
everywhere: `src/examples/support.json` records, for each one, the flavors that
cannot express it and those that give different matches. It is re-measured by
the tests (`node scripts/measure-examples.js` updates it).

## Flavors

| Flavor | Engine | Runs as | Flags | Notes |
|---|---|---|---|---|
| `javascript` | V8 `RegExp` | worker thread | `i m s` | No extended mode |
| `pcre2` | PCRE2 10.45 (UTF + Unicode properties) | WebAssembly, run by Node | `i m s x` | Same version on every machine |
| `perl` | Perl 5 | Perl helper | `i m s x` | Supports `\K` |
| `python` | `re` | Python helper | `i m s x` | Named groups are `(?P<name>…)` |
| `.NET` | `System.Text.RegularExpressions` (.NET 8) | C# helper | `i m s x` | |
| `java` | `java.util.regex` (Java 21) | Java helper | `i m s x` | |
| `ruby` | Onigmo | Ruby helper | `i s x` | `^` and `$` are always line-based, so `m` is rejected |
| `go` | RE2 (`regexp`, Go 1.24) | WebAssembly, run by Node | `i m s` | Linear time. No backreferences, lookarounds or `x` |
| `rust` | `regex` crate | WASM, in-process | `i m s x` | Linear time. No backreferences or lookarounds |
| `posix` | POSIX ERE: `regcomp` with `REG_EXTENDED` (musl) | WebAssembly, run by Node | `i m` | Leftmost-longest. `m` is `REG_NEWLINE`; no `s` or `x` |
| `cpp` | C++ `std::regex`, ECMAScript grammar (libstdc++) | C++ helper (g++) | `i m` | No lookbehind, named groups, `s` or inline flags |
| `icu` | ICU 74 (`uregex`) | C++ helper (g++, libicu) | `i m s x` | The regex of MySQL 8, Swift's `NSRegularExpression`, R's stringi and Android |
| `emacs` | Emacs Lisp regex (`string-match`, Emacs 29) | Emacs Lisp helper (`emacs --batch`) | `i` | Groups are `\( \)`; `^` and `$` are always line-based |

`posix` is the regex of `grep -E`, `sed -E`, `awk` and Bash's `=~`. It runs on
musl's engine (from wasi-libc), so it behaves the same on every machine. It
differs from every other flavor here:

- **Longest match wins.** `a|ab` on `ab` matches `ab`; every other flavor
  matches `a`.
- **Brackets have no escapes.** In `[\d]` the backslash is a literal
  character, and `]` goes first to be a member: `[]a]`.
- **`.` matches newlines** unless `m` is on. `m` (`REG_NEWLINE`) also stops
  `[^…]` at a newline.
- **No `(?…)` syntax** at all: no lazy quantifiers, lookarounds, non-capturing
  or named groups, or inline flags. `a+?` means `(a+)?`.

Translating into `posix` writes only portable POSIX ERE (`[[:digit:]]`, not
`\d`), so the result also works with GNU and BSD tools. POSIX has no named
groups: URDT keeps track of which numbered group each name became, and reports
groups by name as usual.

`cpp` is `std::wregex` from libstdc++, the C++ standard library that GCC
uses, matching text as characters in a UTF-8 locale. Its ECMAScript grammar is
close to JavaScript's, with differences of its own: `\w` and `[[:alpha:]]`
cover Unicode while `\d` does not, `\s` is glibc's whitespace set, and under
`m` lines end at `\n` and `\r` only. It has no named groups either, so names are
kept by number as for `posix`. Other C++ libraries (libc++, MSVC) implement
`std::regex` differently; `urdt doctor` names the one in use.

`icu` is ICU's regex, through its C API. It is close to Java's: the same line
rules (and `\r\n` counts as one break), atomic groups, possessive quantifiers,
`\Q…\E`, `\h`, `\v` and `\R`. Unlike Java, `\d`, `\w`, `\s` and the POSIX
classes cover Unicode, and `^` does not match after a final line break under `m`.
It has no conditionals or recursion.

`emacs` is the regex of Emacs Lisp (`string-match`, `re-search-forward`), run
by a helper in Emacs itself. Its syntax is the inverse of most flavors: groups,
alternation and counts are written `\(…\)`, `\|` and `\{n,m\}`, while
`( ) | { }` are ordinary characters. Brackets follow POSIX rules, with no
escapes inside. Emacs has its own anchors (`` \` `` and `\'` for the text,
`\<` and `\>` for words), and `^` and `$` always match at line breaks. Its
`\w` follows the syntax table: Unicode letters and digits, but not `_`. URDT
uses the standard syntax table, which Fundamental mode starts from. Emacs-only
syntax (syntax classes like `\s_`, categories, `\=`, symbol anchors) is
explained but refused in translation.

Flags are canonical letters: `i` ignore case, `m` multiline anchors, `s` dot
matches newline, `x` extended (whitespace and comments). A flag a flavor cannot
express is rejected rather than ignored.

All indexes are **UTF-16 code units**, so offsets agree across flavors and with
JavaScript strings. For example, an emoji counts as 2.

## How it works

```
CLI / API  ──►  Node.js orchestrator (urdt-node-orchestrator)
                   │
                   ├─ urdt-core-rs (Rust → WASM): AST parser, transpiler, rust engine
                   │
                   └─ engine helpers (engines/*): persistent processes, one JSON
                      line per request and per reply, killed if they overrun
```

- **Write once, run everywhere.** With `--flavor all`, the pattern is
  translated from its `--source` flavor into each other flavor, keeping its
  meaning (see [Translation](#translation)). A flavor that cannot express the
  pattern is reported as `skipped`, with the reason. URDT does not guess.
- **Consensus.** Multi-flavor runs report whether the flavors agree on
  validity and on matches.
- **Safety.** Every match has a 200 ms budget (see below). Results are capped
  at 10,000 matches (flagged `truncated`). The Rust core never panics on user
  input, and limits compiled patterns to 10 MB.

## Time limits

Every backtracking engine is stopped once a match exceeds its budget, 200 ms by
default (`--timeout <ms>`, or `timeoutMs` in the API). A stopped match returns
`isValid: false` and `timedOut: true`. PCRE2 may instead report its own
`match limit exceeded` error. Its limit counts steps, not time, so whether it
fires before the watchdog depends on how fast the machine is. Running as
WebAssembly, the watchdog usually comes first.

| Flavor | Stopped by | Process after a stop |
|---|---|---|
| `javascript` | worker thread terminated | new worker per call |
| `pcre2` | the watchdog, or PCRE2's built-in match limit on fast machines | restarted on the next call (about 50 ms) if the watchdog fired |
| `.NET` | `matchTimeout` | keeps running |
| `java` | input wrapper that checks the deadline | keeps running |
| `ruby` | `Regexp` `timeout:` | keeps running |
| `perl`, `python` | watchdog kill (their engines can't be interrupted) | restarted on the next call |
| `go` | the watchdog, only on very long texts: linear time, but as WebAssembly about 35 ms per 100,000 characters | restarted on the next call |
| `rust` | not needed: linear time | — |
| `posix` | not needed in practice: musl's engine does not backtrack | restarted on the next call if the watchdog fires |
| `cpp` | watchdog kill (`std::regex` has no time limit) | restarted on the next call |
| `icu` | ICU's match callback, at the deadline | keeps running |
| `emacs` | watchdog kill (Emacs's matcher can't be interrupted) | restarted on the next call |

Helpers start once and are reused. Startup has its own budget and never counts
against the match budget. A warm helper typically answers in a few
milliseconds. On `(a+)+\1$` against 30 `a`s, every backtracking engine
stopped within about 185–250 ms in testing. The watchdog allows 50 ms past the
budget before it kills a helper.

## Result shape

```json
{
  "flavor": "python",
  "isValid": true,
  "error": null,
  "metrics": { "executionTimeMs": 31.2 },
  "matches": [{ "value": "2024-05", "index": 9, "groups": { "y": "2024", "m": "05" } }],
  "truncated": false,
  "timedOut": false
}
```

This is the spec's `URDTResponse`, and `tests/schema.test.js` checks every
flavor's output against it. URDT adds three things:

- **`truncated`:** results stopped at the 10,000-match cap.
- **`timedOut`:** the match was stopped at its time budget.
- **`error.indexSource`:** where the error position came from (below).

Groups that did not take part in a match are `null`, because JSON has no
`undefined`. `metrics.stepsTaken` is optional in the spec, and none of the
engines exposes a step count, so it is omitted.

### Error positions

An invalid pattern returns `isValid: false` and
`error: { message, index, indexSource }`. `index` is a UTF-16 offset into the
pattern. `indexSource` says where it came from:

| `indexSource` | Meaning | Flavors |
|---|---|---|
| `engine` | The flavor's own engine reported it. PCRE2's byte offsets and Python's code-point offsets are converted to UTF-16, and Perl's is read from its `<-- HERE` marker | `pcre2`, `perl`, `python`, `.NET`, `java`, `rust`, `icu` |
| `core` | The engine gives no position, so URDT's universal parser supplies one | `javascript`, `ruby`, `go`, `posix`, `cpp`, `emacs` |
| `none` | Not a place in the pattern (a timeout, an unsupported flag, a helper failure); `index` is 0 | any |

Engines disagree about *where* an error is. For `ab(cd`, Python and Rust
point at the unclosed `(` (2), while PCRE2, .NET and Java point at the end
(5). URDT reports each engine's own answer.

## Validation and feature support

`--validate` (or `validatePattern`) checks a pattern without matching it:

- **The flavor's own engine decides** `isValid` and `error`.
- **The Rust core explains.** Its universal parser reads the union of all
  flavors' syntax and returns the AST, the features the pattern uses, and
  warnings that point at the exact span a flavor rejects, or accepts with a
  different meaning. `coreAgrees` says whether this static check reached the
  same verdict as the engine.

```bash
node src/cli.js -p '(?<=a)b' -F all -s pcre2 --validate
# validIn: javascript, pcre2, perl, python, .NET, java, ruby
# invalidIn: go, rust  ("lookbehind (?<=…) is not supported by go", span [0, 6])
```

The table below is measured, not assumed. Each cell comes from running a probe
pattern on that flavor's real engine (`tests/feature-probes.js`), and
`tests/features.test.js` re-checks every cell on each run. ⚠️ means the engine
accepts the syntax but reads it differently. For example, JavaScript reads
`\A` as a literal `A`.

| Feature | `javascript` | `pcre2` | `perl` | `python` | `.NET` | `java` | `ruby` | `go` | `rust` | `posix` | `cpp` | `icu` | `emacs` |
|---|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| `assertion_conditional` | ❌ | ✅ | ✅ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ⚠️ |
| `atomic_group` | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ✅ | ⚠️ |
| `backreference` | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ⚠️ | ✅ | ✅ | ✅ |
| `comment_group` | ❌ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ | ✅ | ⚠️ |
| `conditional` | ❌ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ⚠️ |
| `continue_anchor` | ⚠️ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ⚠️ | ⚠️ | ✅ | ⚠️ |
| `end_of_text` | ⚠️ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ⚠️ | ⚠️ | ✅ | ✅ |
| `end_of_text_before_newline` | ⚠️ | ✅ | ✅ | ⚠️ | ✅ | ✅ | ✅ | ❌ | ❌ | ⚠️ | ⚠️ | ✅ | ⚠️ |
| `horizontal_space` | ⚠️ | ✅ | ✅ | ❌ | ❌ | ✅ | ⚠️ | ❌ | ❌ | ⚠️ | ⚠️ | ✅ | ⚠️ |
| `inline_flags` | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ | ⚠️ |
| `keep_out` | ⚠️ | ✅ | ✅ | ❌ | ❌ | ❌ | ✅ | ❌ | ❌ | ⚠️ | ⚠️ | ⚠️ | ⚠️ |
| `linebreak` | ⚠️ | ✅ | ✅ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ⚠️ | ⚠️ | ✅ | ⚠️ |
| `lookahead` | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ | ⚠️ |
| `lookbehind` | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ✅ | ⚠️ |
| `named_backreference` | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ✅ | ⚠️ |
| `named_group_angle` | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ | ⚠️ |
| `named_group_python` | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ⚠️ |
| `named_group_quote` | ❌ | ✅ | ✅ | ❌ | ✅ | ❌ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ⚠️ |
| `oniguruma_subroutine` | ⚠️ | ✅ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ | ❌ | ⚠️ | ⚠️ | ⚠️ | ⚠️ |
| `posix_class` | ⚠️ | ✅ | ✅ | ⚠️ | ⚠️ | ⚠️ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `possessive_quantifier` | ❌ | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ❌ | ⚠️ | ⚠️ | ⚠️ | ✅ | ⚠️ |
| `python_named_backreference` | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ⚠️ |
| `quote_meta` | ⚠️ | ✅ | ⚠️ | ❌ | ❌ | ✅ | ⚠️ | ✅ | ❌ | ⚠️ | ⚠️ | ✅ | ⚠️ |
| `recursion` | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ⚠️ |
| `relative_backreference` | ⚠️ | ✅ | ✅ | ❌ | ❌ | ❌ | ⚠️ | ❌ | ❌ | ❌ | ❌ | ❌ | ⚠️ |
| `ruby_relative_backreference` | ⚠️ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ | ❌ | ⚠️ | ⚠️ | ❌ | ⚠️ |
| `scoped_flags` | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ | ⚠️ |
| `start_of_text` | ⚠️ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ⚠️ | ⚠️ | ✅ | ✅ |
| `unicode_property` | ⚠️ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ | ⚠️ |
| `vertical_space` | ⚠️ | ✅ | ✅ | ⚠️ | ⚠️ | ✅ | ⚠️ | ⚠️ | ⚠️ | ⚠️ | ⚠️ | ✅ | ⚠️ |

Measured on Node 22, PCRE2 10.45, Perl 5.38, Python 3.13, .NET 8, Java 21,
Ruby 3.3, Go 1.24, Rust `regex` 1.x, musl's POSIX regex (wasi-libc),
libstdc++ 13 (`std::regex`), ICU 74 and Emacs 29. Other versions can differ: for
example, Python 3.14 adds `\z`.

## Translation

The translator parses the pattern with the universal parser, then writes it
out again in the target flavor's syntax, so that it keeps its **meaning**, not
just its spelling. Each construct ends up one of three ways:

- **Exact:** the translation matches the same text. If the text had to change,
  the change is listed in `rewrites`.
- **Warned:** no exact equivalent exists. For example, `\w` covers Unicode in
  PCRE2 but only ASCII in JavaScript. The translation keeps the construct and
  explains the difference in `warnings`.
- **Refused:** the target has nothing equivalent, such as lookbehind in Go. The
  flavor is reported as `skipped` (or `notExpressibleIn` when validating),
  with the reason.

Some of the rewrites it makes:

| Source → target | Becomes | Why |
|---|---|---|
| `a++b` (PCRE2) → .NET | `(?>a+)b` | .NET has atomic groups but no possessive quantifiers |
| `ab\Z` (PCRE2) → JavaScript | `ab(?=\n?$)` | JavaScript has no `\Z`; its `$` means the true end |
| `ab$` (PCRE2) → Go | refused | Go's `$` cannot allow a final newline, and Go has no lookahead |
| `^b` (Ruby) → PCRE2 | `(?m:^)b` | Ruby's `^` is always line-based |
| `(?s)a.b` (PCRE2) → Ruby | `(?m)a.b` | Ruby spells "dot matches newline" as `m` |
| `a.b` (Python) → JavaScript | `a[^\n]b` | JavaScript's `.` also excludes `\r`, U+2028 and U+2029 |
| `\d` (JavaScript) → Python | `[0-9]` | Python's `\d` also matches other scripts' digits |
| `\d` (Python) → Java | `\p{Nd}` | Java's `\d` is ASCII-only |
| `[[:alpha:]]` (PCRE2) → Java | `[\p{L}]` | Java has no POSIX brackets |
| `(?<n>a)(b)\2` (PCRE2) → .NET | `(?<n>a)(b)\1` | .NET numbers unnamed groups before named ones |
| `a(?#note)b` (PCRE2) → JavaScript | `ab` | JavaScript has no comment groups |
| `a\hb` (PCRE2) → Python | `a[\t  …]b` | Python has no `\h`, so its set is spelled out (space, tab, U+00A0, U+1680, …) |
| `\h+` (Ruby) → PCRE2 | `[0-9A-Fa-f]+` | Ruby's `\h` is a hex digit |
| `a\vb` (Python) → PCRE2 | `a\x0Bb` | Python's `\v` is the vertical tab; PCRE2's is any vertical whitespace |
| `a\Rb` (PCRE2) → Python | `a(?>\r\n\|[\n\x0B\f\r…])b` | `\R` spelled out, atomic like the original |
| `(a)(b)\g{-1}` (PCRE2) → JavaScript | `(a)(b)\2` | relative backreference resolved to its group |
| `a(?R)?b` (PCRE2) → Ruby | `a\g<0>?b` | Ruby spells recursion `\g<0>` |
| `(?<y>\d{4})(?:-\d\d)?` (PCRE2) → POSIX | `([[:digit:]]{4})(-[[:digit:]][[:digit:]])?` | POSIX has only capturing groups and no `\d`; group 1 is still reported as `y` |
| `a.b` (PCRE2) → POSIX | `a[^⏎]b` | POSIX's `.` matches newlines, so a real newline (⏎) goes in the bracket: brackets have no escapes |
| `[\d.]` (POSIX) → PCRE2 | `[\\d.]` | in POSIX the backslash is a member, not an escape |
| `a+?` (POSIX) → PCRE2 | `(?:a+)?` | POSIX stacks quantifiers; there is no lazy `+?` |
| `(?<w>ab)x\k<w>` (PCRE2) → C++ | `(ab)x\1` | `std::regex` has no named groups; the group is still reported as `w` |
| `a.b` under `s` (PCRE2) → C++ | `a[\s\S]b` | `std::regex` has no `s` flag |
| `(?<y>\d{4})\|(?:a\|b){2}` (PCRE2) → Emacs | `\([[:digit:]]\{4\}\)\\|\(?:a\\|b\)\{2\}` | Emacs writes groups, `\|` and counts with a backslash; group 1 is still reported as `y` |
| `\(ab\\|cd\)+(x)` (Emacs) → PCRE2 | `(ab\|cd)+\(x\)` | in Emacs, `(x)` is plain text |
| `\w+` (Emacs) → Java | `[^\W_]+` | Emacs's `\w` has no underscore |
| `^b$` under `m` (PCRE2) → JavaScript | `(?:(?<![\s\S])\|(?<=[\n])(?=[\s\S]))b(?:(?![\s\S])\|(?=[\n]))` | JavaScript also breaks lines at `\r`, U+2028 and U+2029, and its `^` matches after a final newline |

Runtime flags are translated too. Ruby is run without `m`, because its anchors
are always line-based. JavaScript and Go are run without `x`, because they have
no such flag and the rewritten pattern doesn't need it.

These rules come from a second measured table, `semantics_table()`. It records
what `$`, `^`, `.`, `\d`, `\w`, `\s` and POSIX classes mean in each flavor,
and how each flavor numbers groups. `tests/semantics.test.js` re-measures it on
every run.

Under `m`, flavors disagree on what ends a line, and the semantics table
records it. JavaScript also breaks lines at `\r`, U+2028 and U+2029. Java also
breaks them at `\r`, U+0085, U+2028 and U+2029, and counts `\r\n` as one break.
JavaScript, Python, .NET, Go and Rust match `^` after a final newline. Where
source and target disagree, `^` and `$` are written with lookarounds that keep
the source's exact rules.

`tests/translation.test.js` translates 72 constructs between every pair of
flavors, about 9,500 pairs, and runs both engines on each. A translation must
match exactly what the source matched, or carry a warning, or be refused. A
silent change in meaning fails the test. Current result: about 7,560 exact, 488
warned, 1,457 refused.

```js
import { translatePattern } from '@urdt/core';
translatePattern('ab\\Z', 'pcre2', 'javascript');
// { ok: true, pattern: 'ab(?=\\n?$)', flags: '', rewrites: ['\\Z written as (?=\\n?$) for javascript'], warnings: [], groupNames: [] }
```

## Explanations

`--explain` prints a plain-language breakdown of a pattern, part by part, as
the chosen flavor reads it. Notes (`↳`) say where other flavors differ, and
come from the same measured tables the translator uses. `--verbose` prints the
same breakdown to stderr while a match or validation runs, so stdout stays
JSON.

```
$ node src/cli.js -p '(?<=\$)\d+(?:\.\d\d)?' -F pcre2 --explain
(?<=\$)\d+(?:\.\d\d)?   [pcre2]
├─ (?<=\$)         preceded by (lookbehind, not part of the match):
│                  ↳ lookbehind (?<=…): not supported in go, rust
│  └─ \$           the character "$"
├─ \d+             a digit (any script), one or more times
│                  ↳ \d: ASCII 0-9 only in javascript, java, ruby, go; any Unicode decimal digit in pcre2, perl, python, .NET, rust
└─ (?:\.\d\d)?     optionally:
   └─ (?:\.\d\d)   a group (not captured)
      ├─ \.        the character "."
      ├─ \d        a digit (any script)
      └─ \d        a digit (any script)
```

Descriptions follow the chosen flavor. `a$` is "the very end of the text" in
Go but "the end of the text, or just before a final newline" in Java, and
`\d` is "a digit (0-9)" in JavaScript but "a digit (any script)" in Python.
Group numbers follow the flavor too: .NET counts unnamed groups first, and in
Ruby a plain group in a pattern with named groups is described as not
capturing. Each distinct note is shown once.

As data, an explanation is `{ ok, pattern, flavor, flags, parts }`. Each part
has `text`, `span` (UTF-16), `description`, `notes` and `children`. Send
`"mode": "explain"` in a JSON request to get it, plus the rendered `text`.
`tests/explain.test.js` checks ten reviewed golden explanations
(`tests/golden/explain/`).

### AST

The AST follows the spec's `RegexToken` shape (`"type"` plus `"value"`) and
adds variants for constructs the spec did not list, such as `Lookaround`,
`Backreference`, `Conditional` and `AtomicGroup`. Every node has a `span` in
UTF-16 units:

```json
{ "type": "Quantifier", "value": { "min": 1, "max": null, "greedy": true, "possessive": false,
  "inner": { "type": "Literal", "value": "a", "span": [0, 1] } }, "span": [0, 2] }
```

## Setup

`setup.sh` installs what is missing, builds everything, and runs all tests:

```bash
./setup.sh
```

It needs Ubuntu or Debian with `sudo`. It provides: Node 20+, Rust with
`wasm-pack` and `wasm-opt`, the WASI C toolchain (clang, `wasi-libc`, the
Rust `wasm32-wasip1` target) for building PCRE2, .NET 8 SDK, Java 21, Go,
Ruby, Perl, Python 3, Emacs (`emacs-nox`), g++ for the C++ helper and
`libicu-dev` for the ICU one.

PCRE2 is compiled to WebAssembly from the sources bundled in the `pcre2`
crate, and Node runs it through its built-in WASI. Every machine runs the same
PCRE2 (10.45), instead of whatever version the system has. That matters: the
system's 10.42 and the bundled 10.45 match differently. For example,
`\p{Lu}+` with `i` matches all of `aÉb` in 10.43 and later, but only `É`
before that.

Go is built the same way (`GOOS=wasip1`), so its `regexp` is the Go version it
was built with, on every machine.

### As an npm package

`urdt-node-orchestrator` is the `@urdt/core` package. It ships the built WASM
core, PCRE2, Go and POSIX prebuilt as WebAssembly, the other engine helpers' sources and
TypeScript declarations.

```bash
npm install @urdt/core     # or: npm pack in urdt-node-orchestrator, then install the .tgz
npx urdt doctor            # which flavors are ready, and how to fix the rest
npx urdt build-engines     # build the .NET, Java, C++ and ICU helpers
```

| Flavors | What they need |
|---|---|
| JavaScript, Rust, PCRE2, Go, POSIX | nothing but Node: Rust, PCRE2, Go and POSIX are bundled WebAssembly |
| Python, Perl, Ruby, Emacs | their runtime (Python 3, Perl 5, Ruby 3.2+, Emacs 27+) |
| .NET, Java, C++, ICU | a one-time `urdt build-engines`, with their toolchain installed (.NET 8 SDK, JDK 20+, g++ 11+, libicu-dev) |

`urdt doctor` checks each flavor by running a real match on it:

```
✓ python      ready      Python 3.13.18 · answered in 0.512 ms
✗ java        not built  the engine helper has not been built
              → run `urdt build-engines` (needs JDK 20 or newer)
```

`npm pack` refuses to run without the built WASM core (`scripts/prepack.js`).

## Usage

### CLI

```bash
cd urdt-node-orchestrator

# One flavor
node src/cli.js -p 'a\Kb' -t 'ab' -F perl

# Every flavor, with the pattern written in Python syntax
node src/cli.js -p '(?P<w>ab)(?P=w)' -t 'xababx' -F all -s python
```

| Option | Meaning |
|---|---|
| `-p, --pattern` | Pattern to test (required) |
| `-t, --target` | Text to match (required unless `--validate`) |
| `-f, --flags` | Flags, for example `im` |
| `-F, --flavor` | A flavor name, or `all` (default `javascript`) |
| `-s, --source` | Flavor the pattern is written in, used with `all` (default `javascript`) |
| `--validate` | Check the pattern without matching; `--target` is then not needed |
| `--explain` | Print a plain-language breakdown of the pattern; no `--target` needed |
| `--verbose` | Also print the breakdown to stderr; stdout stays JSON |
| `--timeout` | Match time budget per flavor, in milliseconds (default `200`) |
| `doctor [--json]` | Subcommand: which flavors are ready here, and how to fix the rest |
| `serve [--port 4870] [--host 127.0.0.1]` | Subcommand: the playground, a local web page that runs a pattern on every flavor |
| `build-engines [--strict] [--only …]` | Subcommand: build the .NET, Java, C++ and ICU helpers, and PCRE2, Go and POSIX, which also ship prebuilt. `--only cpp,go` builds just those |
| `--request <file>` | Read a JSON request, or an array of them, from a file (`-` for stdin) |

### JSON requests

The orchestrator also takes the spec's `URDTRequest` as JSON. `targetText` is
the spec's name; `target` works too. Everything except `pattern` is optional:

```bash
echo '{ "pattern": "(?P<y>\\d{4})", "targetText": "in 2024", "flavor": "python" }' \
  | node src/cli.js --request -
```

| Field | Default | Meaning |
|---|---|---|
| `pattern` | required | The regular expression |
| `targetText` (or `target`) | required when `mode` is `match` | Text to match |
| `flags` | `""` | `i`, `m`, `s`, `x` |
| `flavor` | `javascript` | A flavor name, or `all` |
| `source` | `javascript` | The pattern's own flavor, used with `all` |
| `mode` | `match` | `match`, `validate` or `explain` |
| `timeoutMs` | `200` | Match time budget |

An array of requests returns an array of results, in order. A malformed
request returns `isValid: false`, with an error starting `invalid request:`.
From code, use `handleRequest` / `handleRequests` in `src/request.js`.

### JavaScript API

```js
import { runEngine, runAllFlavors, validatePattern, translatePattern, codeSnippet } from '@urdt/core';

const one = await runEngine('java', { pattern: '\\d+', flags: '', target: 'a1 b22' });
const all = await runAllFlavors({ pattern: '(?<y>\\d{4})', source: 'javascript', target: 'in 2024' });
console.log(all.consensus); // { ranFlavors, skippedFlavors, agreeOnValidity, agreeOnMatches }

const check = await validatePattern('go', { pattern: '(?<=a)b' });
console.log(check.isValid, check.warnings[0].message); // false 'lookbehind (?<=…) is not supported by go'

const t = translatePattern('(?<y>\\d{4})', 'pcre2', 'python');
console.log(codeSnippet('python', t.pattern, t.flags).code);
// import re
//
// regex = re.compile(r"(?P<y>\d{4})")
// matches = [m.group(0) for m in regex.finditer(text)]
```

`codeSnippet(flavor, pattern, flags)` writes the snippets the playground copies.
`tests/snippets.test.js` runs them in each language installed (all but C#,
Rust and Swift on CI) on patterns full of quotes, slashes and `$`, and checks
they find exactly what URDT's engine for that flavor finds.

The WASM core can also be used on its own:

- `analyze_pattern(pattern, flavor, flags)`: AST, features and warnings.
  `compile_and_validate(pattern, flavor)` is the same check with no flags.
- `feature_support()`: the support table above.
- `transpile_pattern(pattern, from, to, flags)`: translates a pattern between
  flavors. Returns the pattern, the flags to run it with, `rewrites` and
  `warnings`.
- `semantics_table()`: what shared syntax means in each flavor.
- `explain_pattern(pattern, flavor, flags)`: the breakdown above, as data.
  `src/explain.js` has `explainPattern` and `renderExplanation`.

## Tests

```bash
(cd urdt-core-rs && cargo test)               # parser, transpiler, matcher, explainer
(cd urdt-node-orchestrator && npm test)       # cross-flavor suite, tables, translation, packaging
(cd urdt-node-orchestrator && npm run typecheck)  # TypeScript declarations
```

CI runs `setup.sh` on every pull request (`.github/workflows/ci.yml`), then
`npm run check-package`. That packs `@urdt/core`, installs the tarball into an
empty project, and uses it with nothing on PATH but Node. The flavors that ship
as WebAssembly must work, and `urdt doctor` must name a fix for the others.

### Releasing

`.github/workflows/release.yml` publishes `@urdt/core` to npm, with
provenance, when a version tag is pushed. It runs only after two things you
set up:

1. an npm token with publish rights, stored as the `NPM_TOKEN` repository
   secret (Settings → Secrets and variables → Actions);
2. a tag that matches `version` in `urdt-node-orchestrator/package.json`,
   for example `git tag v1.0.0 && git push origin v1.0.0`.

The workflow builds everything, runs every test and the package check, and
publishes only if all of them pass. `CHANGELOG.md` lists what each version
contains.

## Known limits

- **The static check approximates some scoping.** Inline flags such as `(?x)`
  are treated as applying to the rest of the pattern, not only the enclosing
  group. Rules that depend on group numbers (for example, a backreference to a
  group that does not exist) are left to each engine.
- **Some translations carry a warning, not an exact match:**
  - `\R` spelled out for JavaScript, Go and Rust can backtrack into `\r\n`;
    they have no atomic groups.
  - Go and Rust cannot keep another flavor's line rules under `m`; they have
    no lookarounds.
  - Unicode `\w` or `\s` moved to an ASCII-only flavor has no exact
    equivalent.
  - Between `posix` and any other flavor, alternation or more than one
    variable quantifier can pick a different match: POSIX takes the longest,
    the others the first that succeeds.
  - Under `m`, `posix`'s `[^…]` never matches a newline; other flavors'
    negated classes do.
- **`\b` follows each flavor's own word characters.** It is not rewritten.
- **Some constructs exist only in some engines, so they are refused
  elsewhere:**
  - recursion: PCRE2, Perl and Ruby;
  - conditionals on an assertion: PCRE2, Perl and .NET;
  - backreferences: everything except Go, Rust and POSIX (musl accepts `\1` in
    ERE but never matches it; GNU supports it);
  - lazy quantifiers, lookarounds, `\b` and inline flags: not in POSIX ERE.
- **A Perl or Python timeout costs a restart.** Their engines can't be
  interrupted, so the watchdog kills the helper and the next call starts a
  fresh one, which takes about 30 ms.
- **Rust has no time limit.** It runs in-process and in linear time, so only
  the input size bounds it.
- **Some error positions come from URDT, not the engine.** JavaScript, Ruby
  and Go report no position, so URDT's parser supplies one
  (`indexSource: "core"`). It can point somewhere other than where that engine
  would.

The design specs are in the repository root: `specification document outlines.md`
(orchestrator) and `specification document serves md` (Rust engine).

## License

MIT, see [LICENSE](LICENSE).
