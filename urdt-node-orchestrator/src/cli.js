#!/usr/bin/env node
// urdt: test or validate a pattern on one flavor, or on all of them at once.
//   node src/cli.js -p '(?<y>\d{4})' -t 'in 2024' -F all -s javascript
//   node src/cli.js -p '(?<=a)b' -F all --validate
import { Command } from 'commander';
import { FLAVORS } from './engines/common.js';
import { runEngine, runAllFlavors, validatePattern, validateAllFlavors } from './engines/index.js';

const program = new Command();
program
  .name('urdt')
  .description('Universal Regex Designer & Tester')
  .requiredOption('-p, --pattern <pattern>', 'regular expression to test')
  .option('-t, --target <text>', 'text to match against (required unless --validate)')
  .option('-f, --flags <flags>', 'flags: i, m, s, x (subset supported per flavor)', '')
  .option('-F, --flavor <flavor>', `${FLAVORS.join(' | ')} | all`, 'javascript')
  .option('-s, --source <flavor>', 'flavor the pattern is written in (used with --flavor all)', 'javascript')
  .option('--validate', 'check the pattern without matching: validity, AST, features and warnings')
  .option('--timeout <ms>', 'match time budget per flavor, in milliseconds', (v) => Number.parseInt(v, 10), 200);

program.parse();
const opts = program.opts();

if (!Number.isInteger(opts.timeout) || opts.timeout <= 0) {
  program.error('error: --timeout must be a positive whole number of milliseconds');
}
if (!opts.validate && opts.target === undefined) {
  program.error("error: required option '-t, --target <text>' not specified (or pass --validate)");
}

const all = opts.flavor === 'all';
const { pattern, flags, source, target, timeout: timeoutMs } = opts;
let output;
if (opts.validate) {
  output = all ? await validateAllFlavors({ pattern, source, flags }) : await validatePattern(opts.flavor, { pattern, flags });
} else {
  output = all
    ? await runAllFlavors({ pattern, source, flags, target, timeoutMs })
    : await runEngine(opts.flavor, { pattern, flags, target, timeoutMs });
}

console.log(JSON.stringify(output, null, 2));
process.exitCode = output.isValid === false || output.results?.some((r) => r.isValid === false && !r.skipped) ? 1 : 0;
