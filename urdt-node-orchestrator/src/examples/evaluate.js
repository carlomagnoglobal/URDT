// What an example does: its matches on its own flavor, and which other flavors
// cannot express it or give different matches.
import { runAllFlavors, runEngine } from '../engines/index.js';

const TIMEOUT_MS = 2_000;

export async function evaluateExample({ pattern, flags, flavor, text }) {
  const own = await runEngine(flavor, { pattern, flags, target: text, timeoutMs: TIMEOUT_MS });
  if (!own.isValid) return { error: own.error.message };
  const matches = own.matches.map((m) => m.value);
  const expected = JSON.stringify(matches);
  const { results } = await runAllFlavors({ pattern, source: flavor, flags, target: text, timeoutMs: TIMEOUT_MS });
  const same = (r) => r.isValid && JSON.stringify(r.matches.map((m) => m.value)) === expected;
  return {
    matches,
    unsupported: results.filter((r) => r.skipped && !r.unavailable).map((r) => r.flavor),
    differs: results.filter((r) => !r.skipped && !same(r)).map((r) => r.flavor),
    unavailable: results.filter((r) => r.unavailable),
  };
}
