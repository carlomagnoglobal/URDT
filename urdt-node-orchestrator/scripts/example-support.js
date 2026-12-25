// How each example does on the flavors other than its own.
import { listExamples } from '../src/examples/index.js';
import { runAllFlavors } from '../src/engines/index.js';
import { stopHelpers } from '../src/engines/subprocess.js';

const values = (r) => JSON.stringify(r.matches.map((m) => m.value));

export async function measureExamples() {
  const support = {};
  for (const e of listExamples()) {
    const { results } = await runAllFlavors({ pattern: e.pattern, source: e.flavor, flags: e.flags, target: e.text, timeoutMs: 2_000 });
    const missing = results.find((r) => r.unavailable);
    if (missing) throw new Error(`cannot measure: ${missing.reason}`);
    const expected = JSON.stringify(e.matches);
    const unsupported = results.filter((r) => r.skipped).map((r) => r.flavor);
    const differs = results.filter((r) => !r.skipped && !(r.isValid && values(r) === expected)).map((r) => r.flavor);
    if (differs.length || unsupported.length) support[e.id] = { differs, unsupported };
  }
  stopHelpers();
  return support;
}
