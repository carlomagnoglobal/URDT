// Re-measures src/examples/support.json: runs every example on every flavor.
//   node scripts/measure-examples.js
import { writeFileSync } from 'node:fs';
import { measureExamples } from './example-support.js';

const support = await measureExamples();
const lines = Object.entries(support).map(([id, s]) => ` ${JSON.stringify(id)}: ${JSON.stringify(s)}`);
writeFileSync(new URL('../src/examples/support.json', import.meta.url), `{\n${lines.join(',\n')}\n}\n`);
console.log(`measured ${lines.length} examples that are not the same everywhere`);
