// How each example does on the flavors other than its own.
import { listExamples } from '../src/examples/index.js';
import { evaluateExample } from '../src/examples/evaluate.js';
import { stopHelpers } from '../src/engines/subprocess.js';

export async function measureExamples() {
  const support = {};
  for (const e of listExamples()) {
    const { differs, unsupported, unavailable, error } = await evaluateExample(e);
    if (error) throw new Error(`${e.id}: ${error}`);
    if (unavailable.length) throw new Error(`cannot measure: ${unavailable[0].reason}`);
    if (differs.length || unsupported.length) support[e.id] = { differs, unsupported };
  }
  stopHelpers();
  return support;
}
