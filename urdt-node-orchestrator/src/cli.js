#!/usr/bin/env node
// urdt: test or validate a pattern on one flavor, or on all of them at once.
//   node src/cli.js -p '(?<y>\d{4})' -t 'in 2024' -F all -s javascript
//   node src/cli.js -p '(?<=a)b' -F all --validate
//   node src/cli.js --request request.json     (or --request - to read stdin)
//   node src/cli.js -p '(?<y>\d{4})' -F python --explain
//   node src/cli.js doctor [--json]          which flavors are ready, and how to fix the rest
//   node src/cli.js build-engines [--strict] [--only pcre2,go]  build the PCRE2, .NET, Java and Go helpers
//   node src/cli.js examples [--category logs] [--use extract] [--search iso] [--json]
//   node src/cli.js examples <id> [-F all]   run one example, on its own flavor unless told otherwise
//   node src/cli.js serve [--port 4870] [--host 127.0.0.1]  the playground, in a browser
import { readFileSync } from 'node:fs';
import { Command } from 'commander';
import { FLAVORS } from './engines/common.js';
import { handleRequests } from './request.js';
import { explainPattern, renderExplanation } from './explain.js';
import { doctor, renderDoctor } from './doctor.js';
import { buildEngines } from './build-engines.js';

// Subcommands come first; everything else is a match, validation or explanation.
const [subcommand, ...rest] = process.argv.slice(2);
if (subcommand === 'doctor') {
  const entries = await doctor();
  console.log(rest.includes('--json') ? JSON.stringify(entries, null, 2) : renderDoctor(entries));
  process.exit(entries.every((e) => e.status === 'ready') ? 0 : 1);
}
if (subcommand === 'build-engines') {
  // --only pcre2,go rebuilds just those helpers.
  const at = rest.indexOf('--only');
  const only = at >= 0 ? (rest[at + 1] ?? '').split(',').filter(Boolean) : undefined;
  const results = buildEngines({ only });
  const ok = results.every((r) => r.status === 'built') || (!rest.includes('--strict') && !results.some((r) => r.status === 'failed'));
  process.exit(ok ? 0 : 1);
}
if (subcommand === 'examples') {
  const { EXAMPLE_CATEGORIES, USES, getExample, listExamples } = await import('./examples/index.js');
  const usage = `usage: urdt examples [--category <c>] [--use <u>] [--search <words>] [--json]
       urdt examples <id> [-F <flavor> | -F all]
categories: ${EXAMPLE_CATEGORIES.map((c) => c.id).join(', ')}
uses: ${USES.join(', ')}`;
  const fail = (message) => {
    console.error(`error: ${message}\n${usage}`);
    process.exit(1);
  };
  const options = {};
  let id;
  let json = false;
  const names = { '--category': 'category', '--use': 'use', '--search': 'search', '-F': 'flavor', '--flavor': 'flavor' };
  for (let i = 0; i < rest.length; i += 1) {
    if (rest[i] === '--json') json = true;
    else if (rest[i] === '--help' || rest[i] === '-h') {
      console.log(usage);
      process.exit(0);
    } else if (Object.hasOwn(names, rest[i])) {
      if (rest[i + 1] === undefined) fail(`${rest[i]} needs a value`);
      options[names[rest[i]]] = rest[i += 1];
    } else if (rest[i].startsWith('-') || id !== undefined) fail(`unexpected argument ${rest[i]}`);
    else id = rest[i];
  }
  if (id !== undefined) {
    const e = getExample(id);
    if (!e) fail(`no example with id '${id}'`);
    const flavor = options.flavor ?? e.flavor;
    const result = await handleRequests({ pattern: e.pattern, flags: e.flags, targetText: e.text, source: e.flavor, flavor, timeoutMs: 2000 });
    console.log(JSON.stringify({ example: e, result }, null, 2));
    process.exit(result.isValid === false ? 1 : 0);
  }
  if (options.flavor !== undefined) fail('-F needs an example id');
  if (options.category && !EXAMPLE_CATEGORIES.some((c) => c.id === options.category)) fail(`unknown category '${options.category}'`);
  if (options.use && !USES.includes(options.use)) fail(`unknown use '${options.use}'`);
  const found = listExamples(options);
  if (json) console.log(JSON.stringify(found, null, 2));
  else {
    for (const e of found) console.log(`${e.id.padEnd(22)} ${e.use.padEnd(8)} ${e.flavor.padEnd(10)} ${e.title}`);
    console.log(`\n${found.length} example${found.length === 1 ? '' : 's'}. Run one with: urdt examples <id> -F all`);
  }
  process.exit(0);
}
if (subcommand === 'serve') {
  const option = (name, fallback) => (rest.includes(name) ? rest[rest.indexOf(name) + 1] : fallback);
  const port = Number.parseInt(option('--port', process.env.PORT ?? '4870'), 10);
  const { startServer } = await import('./serve.js');
  try {
    const { url } = await startServer({ port, host: option('--host', '127.0.0.1') });
    console.error(`URDT playground: ${url}  (Ctrl+C to stop)`);
  } catch (err) {
    console.error(err.code === 'EADDRINUSE' ? `port ${port} is in use; try --port <another>` : err.message);
    process.exit(1);
  }
  const stop = async () => {
    const { stopHelpers } = await import('./engines/subprocess.js');
    stopHelpers();
    process.exit(0);
  };
  process.on('SIGINT', stop);
  process.on('SIGTERM', stop);
  await new Promise(() => {}); // serve until stopped; the open server keeps Node running
}

const program = new Command();
program
  .name('urdt')
  .description('Universal Regex Designer & Tester')
  .option('-p, --pattern <pattern>', 'regular expression to test (required unless --request)')
  .option('-t, --target <text>', 'text to match against (required unless --validate)')
  .option('-f, --flags <flags>', 'flags: i, m, s, x (subset supported per flavor)', '')
  .option('-F, --flavor <flavor>', `${FLAVORS.join(' | ')} | all`, 'javascript')
  .option('-s, --source <flavor>', 'flavor the pattern is written in (used with --flavor all)', 'javascript')
  .option('--validate', 'check the pattern without matching: validity, AST, features and warnings')
  .option('--explain', 'print a plain-language breakdown of the pattern, with notes on other flavors')
  .option('--verbose', 'also print the breakdown to stderr; stdout stays JSON')
  .option('--timeout <ms>', 'match time budget per flavor, in milliseconds', (v) => Number(v), 200)
  .option('--request <file>', 'read a JSON request, or an array of them, from a file ("-" for stdin)');

program.parse();
const opts = program.opts();

let input;
if (opts.request !== undefined) {
  let text;
  try {
    text = readFileSync(opts.request === '-' ? 0 : opts.request, 'utf8');
  } catch (err) {
    program.error(`error: could not read request: ${err.message}`);
  }
  try {
    input = JSON.parse(text);
  } catch (err) {
    program.error(`error: request is not valid JSON: ${err.message}`);
  }
} else {
  if (opts.pattern === undefined) {
    program.error("error: required option '-p, --pattern <pattern>' not specified (or pass --request)");
  }
  if (!Number.isInteger(opts.timeout) || opts.timeout <= 0) {
    program.error('error: --timeout must be a positive whole number of milliseconds');
  }
  if (opts.explain) {
    const explanation = explainPattern(opts.pattern, opts.flavor === 'all' ? opts.source : opts.flavor, opts.flags);
    console.log(renderExplanation(explanation));
    process.exit(explanation.ok ? 0 : 1);
  }
  if (!opts.validate && opts.target === undefined) {
    program.error("error: required option '-t, --target <text>' not specified (or pass --validate or --explain)");
  }
  input = {
    mode: opts.validate ? 'validate' : 'match',
    pattern: opts.pattern,
    targetText: opts.target,
    flags: opts.flags,
    flavor: opts.flavor,
    source: opts.source,
    timeoutMs: opts.timeout,
  };
}

if (opts.verbose) {
  for (const request of Array.isArray(input) ? input : [input]) {
    if (request && typeof request.pattern === 'string') {
      const flavor = request.flavor === 'all' ? (request.source ?? 'javascript') : (request.flavor ?? 'javascript');
      console.error(`${renderExplanation(explainPattern(request.pattern, flavor, request.flags ?? ''))}\n`);
    }
  }
}

const output = await handleRequests(input);
console.log(JSON.stringify(output, null, 2));

const failed = (r) => r.isValid === false || r.results?.some((x) => x.isValid === false && !x.skipped);
process.exitCode = (Array.isArray(output) ? output.some(failed) : failed(output)) ? 1 : 0;
