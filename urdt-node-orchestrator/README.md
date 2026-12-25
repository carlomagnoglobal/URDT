# @urdt/core

Run, validate, translate and explain regular expressions on thirteen real
engines: JavaScript, PCRE2, Perl, Python, .NET, Java, Ruby, Go, Rust, POSIX
ERE (the regex of `grep -E`, `sed -E` and `awk`), C++ `std::regex`, ICU
(MySQL 8, Swift, R's stringi, Android) and Emacs Lisp.

```bash
npm install @urdt/core
npx urdt doctor          # which flavors are ready here, and how to fix the rest
npx urdt build-engines   # build the .NET, Java, C++ and ICU helpers
npx urdt serve           # the playground: every flavor side by side, in a browser
```

JavaScript, Rust, PCRE2, Go and POSIX work right away, with nothing but Node.
Rust, PCRE2 (10.45), Go (1.24) and POSIX (musl) are bundled WebAssembly, the
same on every machine. Python, Perl, Ruby and Emacs need their runtime installed. .NET, Java,
C++ and ICU need their helper built once with `urdt build-engines`, which uses whichever
toolchains the machine has.

```js
import { runEngine, runAllFlavors, translatePattern, explainPattern, renderExplanation } from '@urdt/core';

await runEngine('python', { pattern: '(?P<y>\\d{4})', target: 'in 2024' });
await runAllFlavors({ pattern: '(?<y>\\d{4})', source: 'javascript', target: 'in 2024' });
translatePattern('a++b', 'pcre2', '.NET');           // { ok: true, pattern: '(?>a+)b', ... }
console.log(renderExplanation(explainPattern('(?<=\\$)\\d+', 'pcre2')));
```

```bash
npx urdt -p '(?<y>\d{4})' -t 'in 2024' -F all        # every flavor, with consensus
npx urdt -p '(?<=a)b' -F all --validate               # where is it valid?
npx urdt -p '(["'"'"'])(?:(?!\1).)*\1' -F perl --explain
```

180 example patterns, by category and use, come with the package:
`npx urdt examples`, then `npx urdt examples <id> -F all`. The playground lists
them under **Examples**, and `listExamples()` and `getExample()` return them.

TypeScript declarations are included. Full documentation:
https://github.com/carlomagnoglobal/URDT#readme

MIT licensed.
