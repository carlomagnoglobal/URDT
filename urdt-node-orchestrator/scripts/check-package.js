// Release check: pack @urdt/core, install the tarball into an empty project,
// and use it the way a user would, with nothing on PATH but Node. Run after
// the engines are built (setup.sh), before publishing:
//
//   node scripts/check-package.js
//
// The flavors that ship as WebAssembly (or in the WASM core) must work with
// Node alone; the others must be reported by `urdt doctor` with a fix.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const packageDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const work = mkdtempSync(path.join(tmpdir(), 'urdt-package-'));
const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';
const nodeOnly = { ...process.env, PATH: path.dirname(process.execPath) };
const NODE_ONLY_FLAVORS = ['javascript', 'pcre2', 'go', 'rust', 'posix'];

function check(condition, message) {
  if (!condition) {
    console.error(`✗ ${message}`);
    process.exitCode = 1;
  } else {
    console.log(`✓ ${message}`);
  }
}

try {
  const [packed] = JSON.parse(execFileSync(npm, ['pack', '--json', '--pack-destination', work], { cwd: packageDir, encoding: 'utf8' }));
  const tarball = path.join(work, packed.filename);
  const megabytes = packed.size / 1e6;
  console.log(`packed ${packed.filename}: ${megabytes.toFixed(2)} MB, ${packed.entryCount} files`);
  check(megabytes < 5, `tarball is under 5 MB (${megabytes.toFixed(2)} MB)`);

  const project = path.join(work, 'project');
  execFileSync('mkdir', ['-p', project]);
  writeFileSync(path.join(project, 'package.json'), JSON.stringify({ name: 'urdt-smoke', private: true, type: 'module' }));
  execFileSync(npm, ['install', '--no-audit', '--no-fund', '--silent', tarball], { cwd: project, stdio: 'inherit' });

  // Doctor, with Node alone on PATH.
  const urdt = path.join(project, 'node_modules', '.bin', 'urdt');
  let report;
  try {
    report = execFileSync(urdt, ['doctor', '--json'], { cwd: project, env: nodeOnly, encoding: 'utf8' });
  } catch (err) {
    report = err.stdout; // doctor exits non-zero when some flavors are not ready
  }
  const entries = JSON.parse(report);
  for (const flavor of NODE_ONLY_FLAVORS) {
    const entry = entries.find((e) => e.flavor === flavor);
    check(entry?.status === 'ready', `${flavor} is ready with only Node (${entry?.status}: ${entry?.version ?? entry?.detail})`);
  }
  for (const entry of entries.filter((e) => e.status !== 'ready')) {
    check(Boolean(entry.fix), `${entry.flavor} is ${entry.status}, with a fix: ${entry.fix}`);
  }

  // The API, imported by its package name, translating and matching on every Node-only flavor.
  writeFileSync(path.join(project, 'smoke.js'), `
    import { runAllFlavors, translatePattern, codeSnippet, FLAVORS } from '@urdt/core';
    const out = await runAllFlavors({ pattern: '(?<y>\\\\d{4})-(?<m>\\\\d\\\\d)', source: 'javascript', target: 'in 2024-05' });
    const ok = ${JSON.stringify(NODE_ONLY_FLAVORS)}.map((f) => out.results.find((r) => r.flavor === f))
      .every((r) => r.isValid && r.matches[0]?.groups.y === '2024');
    console.log(JSON.stringify({ ok, flavors: FLAVORS.length, posix: translatePattern('\\\\d+', 'pcre2', 'posix').pattern,
      snippet: codeSnippet('python', '\\\\d+')?.language }));
    process.exit(0);
  `);
  const smoke = JSON.parse(execFileSync(process.execPath, ['smoke.js'], { cwd: project, env: nodeOnly, encoding: 'utf8' }));
  check(smoke.ok, 'runAllFlavors matches and names groups on every Node-only flavor');
  check(smoke.posix === '[[:digit:]]+', `translatePattern works (${smoke.posix})`);
  check(smoke.snippet === 'Python', 'codeSnippet works');
  check(smoke.flavors === entries.length, `doctor covers all ${smoke.flavors} flavors`);

  // The CLI, the way the README shows it.
  const cli = execFileSync(urdt, ['-p', 'a|ab', '-t', 'ab', '-F', 'all', '-s', 'posix'], { cwd: project, env: nodeOnly, encoding: 'utf8' });
  const posix = JSON.parse(cli).results.find((r) => r.flavor === 'posix');
  check(posix?.matches[0]?.value === 'ab', 'the CLI runs: POSIX picks the longest match');
} finally {
  rmSync(work, { recursive: true, force: true });
}
