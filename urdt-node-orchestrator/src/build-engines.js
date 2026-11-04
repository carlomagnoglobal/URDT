// Builds the engine helpers that need compiling (PCRE2, POSIX, .NET, Java, C++, ICU, Go) with
// whatever toolchains this machine has. The interpreted helpers (Python, Perl,
// Ruby) need no build, and JavaScript and Rust ship ready to run. The npm
// package also ships PCRE2, Go and POSIX prebuilt as WebAssembly (urdt-pcre2.wasm,
// urdt-go.wasm, urdt-posix.wasm), so users rarely need those three.
import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { ENGINE_DIR } from './engines/common.js';

// WASI C headers: Debian/Ubuntu's wasi-libc package, or a wasi-sdk sysroot.
const WASI_HEADERS = [
  process.env.URDT_WASI_INCLUDE,
  '/usr/include/wasm32-wasi',
  '/usr/share/wasi-sysroot/include',
  '/opt/wasi-sdk/share/wasi-sysroot/include',
].filter(Boolean);

// An archiver that can index WebAssembly objects. Ubuntu's llvm package puts
// llvm-ar on PATH; versioned packages leave it as llvm-ar-<N> or under
// /usr/lib/llvm-<N>/bin.
function llvmArchiver() {
  const versioned = (() => {
    try {
      return readdirSync('/usr/lib')
        .filter((name) => /^llvm-\d+$/.test(name))
        .sort((a, b) => Number(b.slice(5)) - Number(a.slice(5)))
        .flatMap((name) => [`llvm-ar-${name.slice(5)}`, path.join('/usr/lib', name, 'bin', 'llvm-ar')]);
    } catch {
      return [];
    }
  })();
  const candidates = process.env.URDT_LLVM_AR ? [process.env.URDT_LLVM_AR] : ['llvm-ar', ...versioned];
  return candidates.find((tool) => {
    const probe = spawnSync(tool, ['--version'], { encoding: 'utf8' });
    return !probe.error && probe.status === 0;
  });
}

function wasip1Target() {
  const targets = spawnSync('rustup', ['target', 'list', '--installed'], { encoding: 'utf8' });
  return !targets.error && targets.stdout.split('\n').includes('wasm32-wasip1');
}

function pcre2WasmToolchain() {
  const headers = WASI_HEADERS.find((dir) => existsSync(path.join(dir, 'stdio.h')));
  const hasTarget = wasip1Target();
  const clang = spawnSync('clang', ['--version'], { encoding: 'utf8' });
  const archiver = llvmArchiver();
  const missing = [
    !hasTarget && 'the Rust wasm32-wasip1 target (rustup target add wasm32-wasip1)',
    (clang.error || clang.status !== 0) && 'clang',
    !archiver && 'llvm-ar (the llvm package, or set URDT_LLVM_AR)',
    !headers && 'WASI C headers (the wasi-libc package)',
  ].filter(Boolean);
  return { headers, archiver, missing };
}

const STEPS = [
  {
    flavor: 'pcre2',
    tool: ['cargo', ['--version']],
    needs: 'Rust (cargo), the wasm32-wasip1 target, clang, llvm-ar and the WASI C library',
    cwd: 'pcre2',
    // The PCRE2 sources bundled in pcre2-sys, compiled to WebAssembly. Its build
    // script turns the JIT on for every target, so -USUPPORT_JIT turns it off
    // again: the JIT emits native code, which cannot run inside WebAssembly.
    prepare: () => {
      const { headers, archiver, missing } = pcre2WasmToolchain();
      if (missing.length) return { skip: `needs ${missing.join(', ')}` };
      return {
        env: {
          CC_wasm32_wasip1: 'clang',
          AR_wasm32_wasip1: archiver,
          CFLAGS_wasm32_wasip1: `--target=wasm32-wasi -isystem ${headers} -USUPPORT_JIT`,
          PCRE2_SYS_STATIC: '1',
        },
      };
    },
    run: ['cargo', ['build', '--release', '--target', 'wasm32-wasip1']],
    finish: (dir) => copyFileSync(
      path.join(dir, 'target', 'wasm32-wasip1', 'release', 'urdt-pcre2.wasm'),
      path.join(dir, 'urdt-pcre2.wasm'),
    ),
  },
  {
    flavor: 'posix',
    tool: ['cargo', ['--version']],
    needs: 'Rust (cargo) and the wasm32-wasip1 target',
    cwd: 'posix',
    // musl's POSIX regcomp, from the wasi-libc that Rust's wasm32-wasip1 target
    // ships: no C compiler needed.
    prepare: () => (wasip1Target() ? {} : { skip: 'needs the Rust wasm32-wasip1 target (rustup target add wasm32-wasip1)' }),
    run: ['cargo', ['build', '--release', '--target', 'wasm32-wasip1']],
    finish: (dir) => copyFileSync(
      path.join(dir, 'target', 'wasm32-wasip1', 'release', 'urdt-posix.wasm'),
      path.join(dir, 'urdt-posix.wasm'),
    ),
  },
  {
    flavor: '.NET',
    tool: ['dotnet', ['--version']],
    needs: 'the .NET 8 SDK',
    cwd: 'dotnet',
    run: ['dotnet', ['build', '-c', 'Release', '-o', 'bin']],
  },
  {
    flavor: 'java',
    tool: ['javac', ['-version']],
    needs: 'JDK 20 or newer (for Pattern.namedGroups)',
    minimum: (version) => Number.parseInt(version.match(/javac (\d+)/)?.[1] ?? '0', 10) >= 20,
    cwd: '.',
    run: ['javac', ['-d', 'java/out', 'java/UrdtMatch.java']],
  },
  {
    flavor: 'cpp',
    tool: ['g++', ['--version']],
    // std::regex::multiline arrived in GCC 11.
    needs: 'g++ 11 or newer',
    minimum: (version) => Number.parseInt(version.match(/(\d+)\.\d+\.\d+/)?.[1] ?? '0', 10) >= 11,
    cwd: 'cpp',
    run: ['g++', ['-std=c++17', '-O2', '-pthread', '-o', 'urdt-cpp', 'urdt_match.cpp']],
  },
  {
    flavor: 'icu',
    tool: ['g++', ['--version']],
    needs: 'g++ and the ICU development files (libicu-dev)',
    cwd: 'icu',
    prepare: () => {
      const icu = spawnSync('pkg-config', ['--cflags', '--libs', 'icu-i18n', 'icu-uc'], { encoding: 'utf8' });
      if (icu.error || icu.status !== 0) return { skip: 'needs the ICU development files (libicu-dev, found by pkg-config)' };
      return { args: icu.stdout.trim().split(/\s+/).filter(Boolean) };
    },
    run: ['g++', ['-std=c++17', '-O2', '-o', 'urdt-icu', 'urdt_match.cpp']],
  },
  {
    flavor: 'go',
    tool: ['go', ['version']],
    needs: 'Go 1.22 or newer',
    minimum: (version) => {
      const [, major, minor] = version.match(/go(\d+)\.(\d+)/) ?? [];
      return Number(major) > 1 || (Number(major) === 1 && Number(minor) >= 22);
    },
    cwd: 'go',
    // WebAssembly (WASI), run by Node like PCRE2. -s -w drops debug info.
    prepare: () => ({ env: { GOOS: 'wasip1', GOARCH: 'wasm' } }),
    run: ['go', ['build', '-trimpath', '-ldflags=-s -w', '-o', 'urdt-go.wasm', '.']],
  },
];

function toolVersion([command, args]) {
  const r = spawnSync(command, args, { encoding: 'utf8', timeout: 15_000 });
  if (r.error || r.status !== 0) return null;
  // javac prints its version on stderr; skip JVM banner lines such as "Picked up ...".
  return `${r.stdout}\n${r.stderr}`.split('\n').map((l) => l.trim()).find((l) => l && !l.startsWith('Picked up')) ?? '';
}

/**
 * Build the compiled helpers. `only` limits it to some flavors. Returns one
 * entry per helper: built, skipped (toolchain missing or too old) or failed.
 */
export function buildEngines({ only, log = (line) => console.error(line) } = {}) {
  const results = [];
  for (const step of STEPS) {
    if (only && !only.includes(step.flavor)) continue;
    const version = toolVersion(step.tool);
    if (version === null || (step.minimum && !step.minimum(version))) {
      const detail = `needs ${step.needs}${version ? ` (found: ${version})` : ''}`;
      log(`skip   ${step.flavor}: ${detail}`);
      results.push({ flavor: step.flavor, status: 'skipped', detail });
      continue;
    }
    const prepared = step.prepare ? step.prepare() : {};
    if (prepared.skip) {
      log(`skip   ${step.flavor}: ${prepared.skip}`);
      results.push({ flavor: step.flavor, status: 'skipped', detail: prepared.skip });
      continue;
    }
    log(`build  ${step.flavor} with ${version}`);
    const [command, baseArgs] = step.run;
    // prepare() may add arguments found on this machine (ICU's linker flags).
    const args = [...baseArgs, ...(prepared.args ?? [])];
    const cwd = path.join(ENGINE_DIR, step.cwd);
    const r = spawnSync(command, args, {
      cwd,
      encoding: 'utf8',
      timeout: 600_000,
      env: { ...process.env, ...prepared.env },
    });
    if (r.error || r.status !== 0) {
      const tail = `${r.stdout ?? ''}\n${r.stderr ?? ''}`.trim().split('\n').slice(-8).join('\n');
      log(`FAILED ${step.flavor}:\n${tail || r.error?.message}`);
      results.push({ flavor: step.flavor, status: 'failed', detail: tail || String(r.error?.message) });
      continue;
    }
    try {
      step.finish?.(cwd);
    } catch (err) {
      log(`FAILED ${step.flavor}: ${err.message}`);
      results.push({ flavor: step.flavor, status: 'failed', detail: err.message });
      continue;
    }
    results.push({ flavor: step.flavor, status: 'built', detail: version });
  }
  return results;
}
