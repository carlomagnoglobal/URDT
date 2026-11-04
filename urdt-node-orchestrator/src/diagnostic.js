// Diagnostic script (not the package entry point): validates a pattern in the Rust core, then runs it on every flavor.
import { compile_and_validate } from '../native/urdt-wasm/urdt_core_rs.js';
import pc from 'picocolors';
import { runAllFlavors } from './engines/index.js';

console.log(pc.cyan('\n[URDT System Diagnostic Active]'));

const pattern = '(?<year>\\d{4})-(?<month>\\d{2})';
const validation = JSON.parse(compile_and_validate(pattern, 'javascript'));
console.log(pc.green('Core validation:'), validation.isValid ? 'valid' : validation.error);

const run = await runAllFlavors({ pattern, source: 'javascript', target: 'Released 2024-05 and 2025-11.' });
for (const r of run.results) {
  if (r.skipped) {
    console.log(pc.yellow(`${r.flavor.padEnd(10)} skipped: ${r.reason}`));
  } else {
    const values = r.matches.map((m) => m.value).join(', ');
    console.log(pc.green(`${r.flavor.padEnd(10)}`), r.isValid ? `[${values}]` : r.error.message, pc.gray(`${r.metrics.executionTimeMs}ms`));
  }
}
console.log(pc.cyan('Agreement:'), run.consensus);
