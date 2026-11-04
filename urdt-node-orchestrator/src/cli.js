#!/usr/bin/env node
// urdt: test a pattern on one flavor, or on all of them at once.
//   node src/cli.js --pattern '(?<y>\d{4})' --target 'in 2024' --flavor all --source javascript
import { Command } from 'commander';
import { FLAVORS } from './engines/common.js';
import { runEngine, runAllFlavors } from './engines/index.js';

const program = new Command();
program
  .name('urdt')
  .description('Universal Regex Designer & Tester')
  .requiredOption('-p, --pattern <pattern>', 'regular expression to test')
  .requiredOption('-t, --target <text>', 'text to match against')
  .option('-f, --flags <flags>', 'flags: i, m, s, x (subset supported per flavor)', '')
  .option('-F, --flavor <flavor>', `${FLAVORS.join(' | ')} | all`, 'javascript')
  .option('-s, --source <flavor>', 'flavor the pattern is written in (used with --flavor all)', 'javascript');

program.parse();
const opts = program.opts();

const output = opts.flavor === 'all'
  ? await runAllFlavors({ pattern: opts.pattern, source: opts.source, flags: opts.flags, target: opts.target })
  : await runEngine(opts.flavor, { pattern: opts.pattern, flags: opts.flags, target: opts.target });

console.log(JSON.stringify(output, null, 2));
process.exitCode = output.isValid === false || output.results?.some((r) => r.isValid === false && !r.skipped) ? 1 : 0;
