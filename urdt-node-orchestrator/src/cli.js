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
  .option('--validate', 'check the pattern without matching: validity, AST, features and warnings');

program.parse();
const opts = program.opts();

if (!opts.validate && opts.target === undefined) {
  program.error("error: required option '-t, --target <text>' not specified (or pass --validate)");
}

const all = opts.flavor === 'all';
const { pattern, flags, source, target } = opts;
let output;
if (opts.validate) {
  output = all ? await validateAllFlavors({ pattern, source, flags }) : await validatePattern(opts.flavor, { pattern, flags });
} else {
  output = all ? await runAllFlavors({ pattern, source, flags, target }) : await runEngine(opts.flavor, { pattern, flags, target });
}

console.log(JSON.stringify(output, null, 2));
process.exitCode = output.isValid === false || output.results?.some((r) => r.isValid === false && !r.skipped) ? 1 : 0;
