# @urdt/core

Run, validate, translate and explain regular expressions on nine real
engines: JavaScript, PCRE2, Perl, Python, .NET, Java, Ruby, Go and Rust.

```bash
npm install @urdt/core
npx urdt doctor          # which flavors are ready here, and how to fix the rest
npx urdt build-engines   # build the .NET, Java and Go helpers
```

JavaScript, Rust and PCRE2 work right away, with nothing but Node. Rust and
PCRE2 (10.45, the same on every machine) are bundled WebAssembly. Python, Perl
and Ruby need their runtime installed. .NET, Java and Go need their helper
built once with `urdt build-engines`, which uses whichever toolchains the
machine has.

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

TypeScript declarations are included. Full documentation:
https://github.com/carlomagnoglobal/URDT#readme

MIT licensed.
