// `urdt doctor`: which flavors are ready on this machine, and how to fix the rest.
// Each flavor is checked by running a real one-character match on its engine.
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import path from 'node:path';
import { ENGINE_DIR, FLAVORS } from './engines/common.js';
import { runEngine } from './engines/index.js';
import { stopHelpers } from './engines/subprocess.js';

const env = process.env;

// A compiled helper that names its engine version in its first line.
function nativeHelper(artifact, needs) {
  return {
    artifact,
    command: [path.join(ENGINE_DIR, ...artifact), []],
    versionFrom: (line) => {
      try {
        return JSON.parse(line).version;
      } catch {
        return null;
      }
    },
    build: `run \`urdt build-engines\` (needs ${needs})`,
  };
}

// A WebAssembly helper run by Node. It names its engine version in its first line.
function wasmHelper(artifact, needs) {
  return {
    artifact,
    command: [process.execPath, ['--no-warnings', path.join(ENGINE_DIR, 'run-wasi.mjs'), path.join(ENGINE_DIR, ...artifact)]],
    versionFrom: (line) => {
      try {
        return `${JSON.parse(line).version} (WebAssembly)`;
      } catch {
        return null;
      }
    },
    build: `run \`urdt build-engines\` (needs ${needs})`,
  };
}
const CHECKS = {
  javascript: { version: () => `Node.js ${process.version}` },
  rust: { version: () => 'bundled in the WASM core' },
  pcre2: wasmHelper(['pcre2', 'urdt-pcre2.wasm'], 'Rust, clang, llvm-ar and the WASI C library'),
  perl: { command: [env.URDT_PERL ?? 'perl', ['-e', 'print "Perl $^V"']], install: 'install Perl 5' },
  python: { command: [env.URDT_PYTHON ?? 'python3', ['--version']], install: 'install Python 3' },
  '.NET': {
    command: ['dotnet', ['--version']],
    artifact: ['dotnet', 'bin', 'urdt-dotnet.dll'],
    install: 'install the .NET 8 runtime',
    build: 'run `urdt build-engines` (needs the .NET 8 SDK)',
  },
  java: {
    command: [env.URDT_JAVA ?? 'java', ['-version']],
    artifact: ['java', 'out', 'UrdtMatch.class'],
    install: 'install Java 21',
    build: 'run `urdt build-engines` (needs JDK 20 or newer)',
  },
  ruby: { command: [env.URDT_RUBY ?? 'ruby', ['--version']], install: 'install Ruby 3.2 or newer' },
  emacs: { command: [env.URDT_EMACS ?? 'emacs', ['--version']], install: 'install Emacs 27 or newer (for example the emacs-nox package)' },
  go: wasmHelper(['go', 'urdt-go.wasm'], 'Go 1.22 or newer'),
  posix: wasmHelper(['posix', 'urdt-posix.wasm'], 'Rust and the wasm32-wasip1 target'),
  cpp: nativeHelper(['cpp', 'urdt-cpp'], 'g++ 11 or newer'),
  icu: nativeHelper(['icu', 'urdt-icu'], 'g++ and the ICU development files (libicu-dev)'),
};

function commandVersion([command, args]) {
  const r = spawnSync(command, args, { encoding: 'utf8', timeout: 15_000 });
  if (r.error) return null;
  const text = `${r.stdout}\n${r.stderr}`.split('\n').map((l) => l.trim()).find((l) => l && !l.startsWith('Picked up'));
  return text ?? '';
}

/** One entry per flavor: ready, not built, missing (runtime) or error. */
export async function doctor() {
  const entries = await Promise.all(FLAVORS.map(async (flavor) => {
    const check = CHECKS[flavor];
    if (check.artifact && !existsSync(path.join(ENGINE_DIR, ...check.artifact))) {
      const version = check.versionFrom ? null : check.command ? commandVersion(check.command) : null;
      return { flavor, status: 'not built', version, detail: 'the engine helper has not been built', fix: check.build };
    }
    const raw = check.version ? check.version() : check.command ? commandVersion(check.command) : null;
    const version = check.versionFrom && raw !== null ? check.versionFrom(raw) : raw;
    if (check.command && version === null) {
      return { flavor, status: 'missing', version: null, detail: `${check.command[0]} was not found`, fix: check.install };
    }
    const r = await runEngine(flavor, { pattern: 'a', target: 'ba', timeoutMs: 2_000 });
    if (r.isValid && r.matches.length === 1 && r.matches[0].index === 1) {
      return { flavor, status: 'ready', version, detail: `answered in ${r.metrics.executionTimeMs} ms`, fix: null };
    }
    return { flavor, status: 'error', version, detail: r.error?.message ?? 'unexpected result', fix: check.install ?? check.build ?? null };
  }));
  stopHelpers();
  return entries;
}

export function renderDoctor(entries) {
  const mark = { ready: '✓', 'not built': '✗', missing: '✗', error: '✗' };
  const width = Math.max(...entries.map((e) => e.flavor.length));
  const lines = entries.map((e) => {
    const head = `${mark[e.status]} ${e.flavor.padEnd(width)}  ${e.status.padEnd(9)}`;
    const about = [e.version, e.detail].filter(Boolean).join(' · ');
    return `${head}  ${about}${e.fix ? `\n  ${' '.repeat(width)}  → ${e.fix}` : ''}`;
  });
  const ready = entries.filter((e) => e.status === 'ready').length;
  return `${lines.join('\n')}\n\n${ready} of ${entries.length} flavors ready.`;
}
