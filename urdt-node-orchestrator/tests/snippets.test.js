// "Copy as code": each snippet is run in its real language on patterns full of
// the characters string literals choke on, and must find exactly what URDT's
// engine for that flavor finds. Languages missing on this machine are skipped.
// (C#, Rust and Swift snippets are checked for shape only: building them here
// takes a project and a package download.)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { FLAVORS } from '../src/engines/common.js';
import { runEngine, translatePattern } from '../src/engines/index.js';
import { stopHelpers } from '../src/engines/subprocess.js';
import { codeSnippet } from '../src/snippets.js';

const SEP = '\u0001';
// Written in PCRE2, then translated to each flavor like the playground does.
const CASES = [
  { pattern: `['"/~\`#$@{}\\\\]+|é\\d`, text: `x'"/~\`#$@{}\\ é5 z` },
  { pattern: `\\)re"|"#|\\$x|#\\{|[(]urdt`, text: `a)re" "# $x #{ (urdt` },
];

const work = mkdtempSync(path.join(tmpdir(), 'urdt-snippets-'));
const available = (cmd, args = ['--version']) => !spawnSync(cmd, args, { encoding: 'utf8' }).error;
const run = (cmd, args, input) => {
  const r = spawnSync(cmd, args, { input, encoding: 'utf8', cwd: work, timeout: 120_000 });
  assert.equal(r.status, 0, `${cmd} failed:\n${r.stderr}`);
  return r.stdout;
};
const file = (name, body) => {
  const where = path.join(work, name);
  writeFileSync(where, body);
  return where;
};

// Each harness reads the text on stdin, runs the snippet, and prints every match followed by SEP.
const HARNESS = {
  javascript: (code, text) => {
    const matches = new Function('text', `${code}\nreturn matches;`)(text);
    return matches.map((m) => m + SEP).join('');
  },
  pcre2: (code, text) => available('php') && run('php', [file('s.php', `<?php\n$text = stream_get_contents(STDIN);\n${code}\nforeach ($all as $m) echo $m, "${'\\x01'}";\n`)], text),
  perl: (code, text) => available('perl') && run('perl', [file('s.pl', `binmode STDIN, ':utf8'; binmode STDOUT, ':utf8';\nmy $text = do { local $/; <STDIN> };\n${code}\nprint "$_\\x01" for @matches;\n`)], text),
  python: (code, text) => available('python3') && run('python3', [file('s.py', `import sys\ntext = sys.stdin.read()\n${code}\nsys.stdout.write("".join(m + "\\x01" for m in matches))\n`)], text),
  ruby: (code, text) => available('ruby') && run('ruby', ['-E', 'UTF-8:UTF-8', file('s.rb', `text = STDIN.read\n${code}\nprint matches.map { |m| m + "\\x01" }.join\n`)], text),
  java: (code, text) => {
    if (!available('java', ['-version'])) return false;
    const body = code.split('\n').filter((l) => !l.startsWith('import')).join('\n');
    return run('java', [file('Main.java', `import java.util.*;\nimport java.util.regex.*;\nimport java.nio.charset.StandardCharsets;\npublic class Main { public static void main(String[] a) throws Exception {\nString text = new String(System.in.readAllBytes(), StandardCharsets.UTF_8);\n${body}\nvar out = new java.io.PrintStream(System.out, true, StandardCharsets.UTF_8);\nfor (String m : matches) out.print(m + "\\u0001");\n} }\n`)], text);
  },
  go: (code, text) => {
    if (!available('go', ['version'])) return false;
    const body = code.split('\n').filter((l) => !l.startsWith('import')).join('\n');
    return run('go', ['run', file('main.go', `package main\nimport ("fmt"; "io"; "os"; "regexp")\nfunc main() {\nraw, _ := io.ReadAll(os.Stdin)\ntext := string(raw)\n${body}\nfor _, m := range matches { fmt.Print(m, "\\x01") }\n_ = regexp.Compile\n}\n`)], text);
  },
  cpp: (code, text) => {
    if (!available('g++')) return false;
    const src = file('s.cpp', `#include <clocale>\n#include <cstdlib>\n#include <iostream>\n#include <iterator>\n${code}\n`.replace(/^std::wregex regex/m, 'int main() {\nstd::setlocale(LC_ALL, "C.UTF-8");\nstd::string in((std::istreambuf_iterator<char>(std::cin)), {});\nstd::wstring text(in.size(), 0); text.resize(std::mbstowcs(text.data(), in.c_str(), in.size()));\nstd::wregex regex') + `\nfor (auto& m : matches) { std::string out(m.size() * 4 + 1, 0); out.resize(std::wcstombs(out.data(), m.c_str(), out.size())); std::cout << out << "\\x01"; }\n}\n`);
    run('g++', ['-std=c++17', '-O0', '-o', path.join(work, 'cpp-snippet'), src]);
    return run(path.join(work, 'cpp-snippet'), [], text);
  },
  emacs: (code, text) => {
    if (!available('emacs')) return false;
    const input = file('emacs-input.txt', text);
    const program = file('s.el', `(set-language-environment "UTF-8")\n(prefer-coding-system 'utf-8)\n(setq text (with-temp-buffer (insert-file-contents ${JSON.stringify(input)}) (buffer-string)))\n(defvar matches)\n${code}\n(dolist (m matches) (princ m) (princ "\\x01"))\n`);
    return run('emacs', ['-Q', '--batch', '-l', program], '');
  },
  posix: (code, text) => {
    if (!available('grep')) return false;
    const command = code.split('\n').find((l) => l.startsWith('grep')).replace('file.txt', file('input.txt', text));
    return run('sh', ['-c', `${command} | tr '\\n' '\\001'`], '');
  },
};

for (const [flavor, harness] of Object.entries(HARNESS)) {
  test(`${flavor} snippet finds what URDT's ${flavor} engine finds`, async (t) => {
    for (const c of CASES) {
      // grep reads line by line, which is POSIX's m (REG_NEWLINE).
      const flags = flavor === 'posix' ? 'm' : '';
      const tr = flavor === 'pcre2' ? { ok: true, pattern: c.pattern, flags } : translatePattern(c.pattern, 'pcre2', flavor, flags);
      assert.equal(tr.ok, true, `${flavor}: ${tr.error}`);
      const expected = (await runEngine(flavor, { pattern: tr.pattern, flags: tr.flags, target: c.text })).matches.map((m) => m.value);
      assert.ok(expected.length > 1, `${flavor}: the case should match several times`);
      const output = harness(codeSnippet(flavor, tr.pattern, tr.flags).code, c.text);
      if (output === false) {
        t.skip('language not installed here');
        return;
      }
      assert.deepEqual(output.split(SEP).slice(0, -1), expected, `${flavor} snippet for ${JSON.stringify(tr.pattern)}`);
    }
  });
}

test('every flavor has a snippet, and the ones not run here carry the pattern intact', () => {
  for (const flavor of FLAVORS) assert.ok(codeSnippet(flavor, 'a', ''), flavor);
  assert.equal(codeSnippet('cobol', 'a'), null);
  assert.match(codeSnippet('.NET', 'a"b', 'i').code, /new Regex\(@"a""b", RegexOptions\.CultureInvariant \| RegexOptions\.IgnoreCase\)/);
  assert.match(codeSnippet('rust', 'a"#b', 'm').code, /Regex::new\(r##"\(\?m\)a"#b"##\)/);
  assert.match(codeSnippet('icu', 'a"#b\n', 's').code, /pattern: ##"a"#b\\##n"##, options: \[\.dotMatchesLineSeparators\]/);
});

test.after(() => {
  rmSync(work, { recursive: true, force: true });
  stopHelpers();
});
