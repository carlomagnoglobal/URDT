// Builds the engine helpers that need compiling (PCRE2, .NET, Java, Go) with
// whatever toolchains this machine has. The interpreted helpers (Python, Perl,
// Ruby) need no build, and JavaScript and Rust ship ready to run.
import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { ENGINE_DIR } from './engines/common.js';

const STEPS = [
  {
    flavor: 'pcre2',
    tool: ['cargo', ['--version']],
    needs: 'Rust (cargo) and the PCRE2 library',
    cwd: 'pcre2',
    run: ['cargo', ['build', '--release']],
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
    flavor: 'go',
    tool: ['go', ['version']],
    needs: 'Go 1.22 or newer',
    cwd: 'go',
    run: ['go', ['build', '-o', 'urdt-go', '.']],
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
    log(`build  ${step.flavor} with ${version}`);
    const [command, args] = step.run;
    const r = spawnSync(command, args, { cwd: path.join(ENGINE_DIR, step.cwd), encoding: 'utf8', timeout: 600_000 });
    if (r.error || r.status !== 0) {
      const tail = `${r.stdout ?? ''}\n${r.stderr ?? ''}`.trim().split('\n').slice(-8).join('\n');
      log(`FAILED ${step.flavor}:\n${tail || r.error?.message}`);
      results.push({ flavor: step.flavor, status: 'failed', detail: tail || String(r.error?.message) });
      continue;
    }
    results.push({ flavor: step.flavor, status: 'built', detail: version });
  }
  return results;
}
