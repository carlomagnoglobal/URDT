# URDT — Universal Regex Designer & Tester

Write a regular expression once and test it on the real engine of nine
languages. URDT runs each pattern natively, returns one result shape for every
flavor, and reports where the flavors disagree.

```bash
node urdt-node-orchestrator/src/cli.js -p '(?<y>\d{4})-(?<m>\d{2})' -t 'Released 2024-05' -F all
```

## Flavors

| Flavor | Engine | Runs as | Flags | Notes |
|---|---|---|---|---|
| `javascript` | V8 `RegExp` | worker thread | `i m s` | No extended mode. Stopped after 200 ms |
| `pcre2` | libpcre2 (UTF + Unicode properties) | Rust helper | `i m s x` | |
| `perl` | Perl 5 | Perl helper | `i m s x` | Supports `\K` |
| `python` | `re` | Python helper | `i m s x` | Named groups are `(?P<name>…)` |
| `.NET` | `System.Text.RegularExpressions` (.NET 8) | C# helper | `i m s x` | |
| `java` | `java.util.regex` (Java 21) | Java helper | `i m s x` | |
| `ruby` | Onigmo | Ruby helper | `i s x` | `^` and `$` are always line-based, so `m` is rejected |
| `go` | RE2 (`regexp`) | Go helper | `i m s` | Linear time. No backreferences, lookarounds or `x` |
| `rust` | `regex` crate | WASM, in-process | `i m s x` | Linear time. No backreferences or lookarounds |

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
                   └─ engine helpers (engines/*): one JSON request on stdin,
                      one JSON reply on stdout, killed at the deadline
```

- **Write once, run everywhere.** With `--flavor all`, the pattern is
  translated from its `--source` flavor into each other flavor. For example,
  Python `(?P<name>…)` becomes `(?<name>…)`. A flavor that cannot express the
  pattern is reported as `skipped`, with the reason. URDT does not guess.
- **Consensus.** Multi-flavor runs report whether the flavors agree on
  validity and on matches.
- **Safety.** Results are capped at 10,000 matches (flagged `truncated`). The
  Rust core never panics on user input, and limits compiled patterns to 10 MB.

## Result shape

```json
{
  "flavor": "python",
  "isValid": true,
  "error": null,
  "metrics": { "executionTimeMs": 31.2 },
  "matches": [{ "value": "2024-05", "index": 9, "groups": { "y": "2024", "m": "05" } }],
  "truncated": false
}
```

Invalid patterns return `isValid: false` and `error: { message, index }`.
Groups that did not take part in a match are `null`.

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

| Feature | `javascript` | `pcre2` | `perl` | `python` | `.NET` | `java` | `ruby` | `go` | `rust` |
|---|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| `atomic_group` | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ |
| `backreference` | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ |
| `comment_group` | ❌ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ❌ |
| `conditional` | ❌ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ | ❌ |
| `continue_anchor` | ⚠️ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ |
| `end_of_text` | ⚠️ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `end_of_text_before_newline` | ⚠️ | ✅ | ✅ | ⚠️ | ✅ | ✅ | ✅ | ❌ | ❌ |
| `inline_flags` | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `keep_out` | ⚠️ | ✅ | ✅ | ❌ | ❌ | ❌ | ✅ | ❌ | ❌ |
| `lookahead` | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ |
| `lookbehind` | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ |
| `named_backreference` | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ |
| `named_group_angle` | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `named_group_python` | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ |
| `named_group_quote` | ❌ | ✅ | ✅ | ❌ | ✅ | ❌ | ✅ | ❌ | ❌ |
| `posix_class` | ⚠️ | ✅ | ✅ | ⚠️ | ⚠️ | ⚠️ | ✅ | ✅ | ✅ |
| `possessive_quantifier` | ❌ | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ | ❌ | ⚠️ |
| `python_named_backreference` | ❌ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ |
| `quote_meta` | ⚠️ | ✅ | ⚠️ | ❌ | ❌ | ✅ | ⚠️ | ✅ | ❌ |
| `recursion` | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| `scoped_flags` | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `start_of_text` | ⚠️ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| `unicode_property` | ⚠️ | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ |

Measured on Node 22, PCRE2 10.42, Perl 5.38, Python 3.13, .NET 8, Java 21,
Ruby 3.3, Go 1.24 and Rust `regex` 1.x. Other versions can differ: for
example, Python 3.14 adds `\z`.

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
`wasm-pack` and `wasm-opt`, PCRE2 headers, .NET 8 SDK, Java 21, Go, Ruby,
Perl and Python 3.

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
| `-t, --target` | Text to match (required) |
| `-f, --flags` | Flags, for example `im` |
| `-F, --flavor` | A flavor name, or `all` (default `javascript`) |
| `-s, --source` | Flavor the pattern is written in, used with `all` (default `javascript`) |
| `--validate` | Check the pattern without matching; `--target` is then not needed |

### JavaScript API

```js
import { runEngine, runAllFlavors, validatePattern } from './src/engines/index.js';

const one = await runEngine('java', { pattern: '\\d+', flags: '', target: 'a1 b22' });
const all = await runAllFlavors({ pattern: '(?<y>\\d{4})', source: 'javascript', target: 'in 2024' });
console.log(all.consensus); // { ranFlavors, skippedFlavors, agreeOnValidity, agreeOnMatches }

const check = await validatePattern('go', { pattern: '(?<=a)b' });
console.log(check.isValid, check.warnings[0].message); // false 'lookbehind (?<=…) is not supported by go'
```

The WASM core can also be used on its own:

- `analyze_pattern(pattern, flavor, flags)`: AST, features and warnings.
  `compile_and_validate(pattern, flavor)` is the same check with no flags.
- `feature_support()`: the support table above.
- `transpile_pattern(pattern, from, to)`: translates a pattern between flavors.

## Tests

```bash
(cd urdt-core-rs && cargo test)          # parser, transpiler, matcher
(cd urdt-node-orchestrator && npm test)  # cross-flavor suite, feature table, WASM size budget
```

CI runs `setup.sh` on every pull request (`.github/workflows/ci.yml`).

## Known limits

- **The static check approximates some scoping.** Inline flags such as `(?x)`
  are treated as applying to the rest of the pattern, not only the enclosing
  group. Rules that depend on group numbers (for example, a backreference to a
  group that does not exist) are left to each engine.
- **The translator handles a subset of syntax.** It covers named groups,
  named backreferences, and the constructs JavaScript cannot express. Other
  differences run as written and show up as disagreements.
- **The 200 ms limit applies to JavaScript only.** Helper flavors have a 5 s
  budget that includes process startup.
- **Error positions are approximate for some flavors.** `error.index` is 0
  for JavaScript, Perl, Ruby, Go and Rust.

The design specs are in the repository root: `specification document outlines.md`
(orchestrator) and `specification document serves md` (Rust engine).

## License

MIT, see [LICENSE](LICENSE).
