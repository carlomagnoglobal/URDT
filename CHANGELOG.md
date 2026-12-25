# Changelog

## 1.0.0 (unreleased)

The first release of `@urdt/core`: write a regular expression once, and run,
validate, translate and explain it on the real engines of thirteen flavors.

### Flavors

| Flavor | Engine | Needs |
|---|---|---|
| `javascript` | V8 `RegExp` | nothing but Node |
| `pcre2` | PCRE2 10.45 | nothing: bundled WebAssembly |
| `go` | Go `regexp` | nothing: bundled WebAssembly |
| `rust` | `regex` crate | nothing: in the WASM core |
| `posix` | POSIX ERE (musl), as in `grep -E` | nothing: bundled WebAssembly |
| `perl`, `python`, `ruby`, `emacs` | Perl 5, `re`, Onigmo, Emacs Lisp regex | their runtime |
| `.NET`, `java`, `cpp`, `icu` | .NET 8, `java.util.regex`, libstdc++ `std::regex`, ICU | `urdt build-engines` once |

### Features

- **One result shape** for every flavor, with UTF-16 indexes, named groups,
  error positions (`indexSource`) and a 200 ms match budget on every engine.
- **Translation that keeps meaning** between every pair of flavors: exact
  rewrites, warnings where no exact form exists, refusals with a reason. Every
  construct and pair is checked on both real engines (about 9,500 pairs).
- **Measured tables** of which syntax each flavor supports and what shared
  syntax means in each, re-checked against the engines on every test run.
- **Explanations** in plain language, with notes where flavors differ.
- **Example library:** 180 original patterns in 12 categories, by use
  (validate, extract, find, split), in the playground, `urdt examples` and
  `GET /api/examples`.
- **Playground** (`urdt serve`): every flavor side by side in a browser,
  with "copy as code" snippets in each flavor's language (Emacs Lisp included).
- **`urdt doctor`** and **`urdt build-engines`**, TypeScript declarations, and
  JSON requests (`--request`).
