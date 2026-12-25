// Registry: runs a pattern on one flavor, or on all of them.
// "Universal" here means write a pattern once in its source flavor and run it
// everywhere, translating syntax with the Rust transpiler where it has a meaning.
import { existsSync } from 'node:fs';
import path from 'node:path';
import { ENGINE_DIR, FLAVORS, MATCH_TIMEOUT_MS, checkFlags, failure } from './common.js';
import { runJavaScript } from './javascript.js';
import { runHelper } from './subprocess.js';
import { transpile_pattern, match_pattern, analyze_pattern } from '../../native/urdt-wasm/urdt_core_rs.js';
import { unifiedResult } from './common.js';

const PYTHON = process.env.URDT_PYTHON ?? 'python3';
const PERL = process.env.URDT_PERL ?? 'perl';
const JAVA = process.env.URDT_JAVA ?? 'java';
const RUBY = process.env.URDT_RUBY ?? 'ruby';
const EMACS = process.env.URDT_EMACS ?? 'emacs';
const JAVA_CLASSES = path.join(ENGINE_DIR, 'java', 'out');
// PCRE2, Go and POSIX are WebAssembly, run by Node itself (engines/run-wasi.mjs).
// --no-warnings: node:wasi announces itself as experimental on stderr.
const wasi = (...file) => ['--no-warnings', path.join(ENGINE_DIR, 'run-wasi.mjs'), path.join(ENGINE_DIR, ...file)];
const DOTNET_DLL = path.join(ENGINE_DIR, 'dotnet', 'bin', 'urdt-dotnet.dll');
const CPP_BIN = path.join(ENGINE_DIR, 'cpp', 'urdt-cpp');
const ICU_BIN = path.join(ENGINE_DIR, 'icu', 'urdt-icu');

// The Rust engine is compiled into the WASM core, so it runs in-process.
function runRust({ pattern, flags, target }) {
  const flagError = checkFlags('rust', flags);
  if (flagError) return Promise.resolve(failure('rust', flagError));
  const started = performance.now();
  const body = JSON.parse(match_pattern(pattern, flags, target));
  const elapsed = performance.now() - started;
  return Promise.resolve(unifiedResult('rust', {
    isValid: body.isValid,
    error: body.error ? { message: body.error, index: body.errorIndex ?? null } : null,
    matches: body.matches,
    truncated: body.truncated,
  }, elapsed));
}

const ENGINES = {
  javascript: ({ pattern, flags, target, timeoutMs }) => runJavaScript(pattern, flags, target, { timeoutMs }),
  rust: runRust,
  java: (req) => runHelper({ flavor: 'java', command: JAVA, args: ['-cp', JAVA_CLASSES, 'UrdtMatch'], ...req }),
  ruby: (req) => runHelper({ flavor: 'ruby', command: RUBY, args: [path.join(ENGINE_DIR, 'ruby', 'urdt_match.rb')], ...req }),
  go: (req) => runHelper({ flavor: 'go', command: process.execPath, args: wasi('go', 'urdt-go.wasm'), ...req }),
  pcre2: (req) => runHelper({ flavor: 'pcre2', command: process.execPath, args: wasi('pcre2', 'urdt-pcre2.wasm'), ...req }),
  posix: (req) => runHelper({ flavor: 'posix', command: process.execPath, args: wasi('posix', 'urdt-posix.wasm'), ...req }),
  perl: (req) => runHelper({
    flavor: 'perl',
    command: PERL,
    args: [path.join(ENGINE_DIR, 'perl', 'urdt_match.pl')],
    ...req,
  }),
  python: (req) => runHelper({
    flavor: 'python',
    command: PYTHON,
    args: [path.join(ENGINE_DIR, 'python', 'urdt_match.py')],
    ...req,
  }),
  '.NET': (req) => runHelper({ flavor: '.NET', command: 'dotnet', args: [DOTNET_DLL], ...req }),
  cpp: (req) => runHelper({ flavor: 'cpp', command: CPP_BIN, args: [], ...req }),
  icu: (req) => runHelper({ flavor: 'icu', command: ICU_BIN, args: [], ...req }),
  emacs: (req) => runHelper({ flavor: 'emacs', command: EMACS, args: ['-Q', '--batch', '-l', path.join(ENGINE_DIR, 'emacs', 'urdt_match.el')], ...req }),
};

/** Run `pattern`, written in `flavor`'s own syntax, against `target`. */
/**
 * `timeoutMs` (default 200) is the match budget; it applies to every backtracking
 * engine. Rust and Go are linear-time, so they cannot run away.
 */
export function runEngine(flavor, { pattern, flags = '', target, timeoutMs = MATCH_TIMEOUT_MS, groupNames }) {
  if (!FLAVORS.includes(flavor)) {
    return Promise.resolve(failure(flavor, `unknown flavor '${flavor}'; expected one of ${FLAVORS.join(', ')}`));
  }
  const flagError = checkFlags(flavor, flags);
  if (flagError) return Promise.resolve(failure(flavor, flagError));
  return ENGINES[flavor]({ pattern, flags, target, timeoutMs, groupNames })
    .then((result) => locateError(result, flavor, pattern, flags));
}

/**
 * Gives every error a numeric `index` (UTF-16, spec: where the pattern failed)
 * and says where it came from:
 * - "engine": the flavor's own engine reported it
 * - "core": the engine gave none (JavaScript, Ruby, Go), so it comes from the
 *   universal parser
 * - "none": not a place in the pattern (timeouts, bad flags, helper failures),
 *   or nobody knows; index is 0
 */
function locateError(result, flavor, pattern, flags) {
  const { error } = result;
  if (!error || error.indexSource) return result;
  if (Number.isInteger(error.index)) {
    return { ...result, error: { ...error, indexSource: 'engine' } };
  }
  const core = JSON.parse(analyze_pattern(pattern, flavor, flags));
  const known = !core.isValid && Number.isInteger(core.error?.index);
  return {
    ...result,
    error: { ...error, index: known ? core.error.index : 0, indexSource: known ? 'core' : 'none' },
  };
}

// Helpers that `urdt build-engines` compiles (the package ships the WebAssembly ones prebuilt).
const BUILT = {
  pcre2: ['pcre2', 'urdt-pcre2.wasm'],
  go: ['go', 'urdt-go.wasm'],
  posix: ['posix', 'urdt-posix.wasm'],
  '.NET': ['dotnet', 'bin', 'urdt-dotnet.dll'],
  java: ['java', 'out', 'UrdtMatch.class'],
  cpp: ['cpp', 'urdt-cpp'],
  icu: ['icu', 'urdt-icu'],
};

/**
 * In a run across flavors, an engine that is not set up on this machine is a
 * skip with `unavailable: true`, not an invalid pattern: its helper is not
 * built, or its runtime (Perl, Python, Ruby, Java, .NET) cannot start.
 */
function unavailableBefore(flavor) {
  const artifact = BUILT[flavor];
  if (artifact && !existsSync(path.join(ENGINE_DIR, ...artifact))) {
    return { flavor, skipped: true, unavailable: true, reason: `${flavor} is not built here; run \`urdt build-engines\`` };
  }
  return null;
}

function unavailableAfter(flavor, result) {
  const message = result.error?.message ?? '';
  if (!message.startsWith('could not start ')) return null;
  return { flavor, skipped: true, unavailable: true, reason: `${flavor} is not installed here (${message.slice('could not start '.length)}); see \`urdt doctor\`` };
}

/**
 * Translate `pattern` from `source` into every flavor and run them all.
 * Flavors the pattern cannot be translated into are reported as skipped, not
 * guessed; so are flavors whose engine is not set up here (`unavailable`).
 */
export async function runAllFlavors({ pattern, source, flags = '', target, timeoutMs = MATCH_TIMEOUT_MS }) {
  const results = await Promise.all(planTranslations(pattern, source, flags).map(async (plan) => {
    if (plan.skipped) return { flavor: plan.flavor, skipped: true, reason: plan.skipped };
    const missing = unavailableBefore(plan.flavor);
    if (missing) return missing;
    const result = await runEngine(plan.flavor, { pattern: plan.pattern, flags: plan.flags, target, timeoutMs, groupNames: plan.groupNames });
    return unavailableAfter(plan.flavor, result) ?? { ...result, pattern: plan.pattern, flags: plan.flags, translation: plan.translation };
  }));

  return { source, pattern, results, consensus: consensus(results) };
}

/**
 * Validate `pattern`, written in `flavor`'s syntax.
 * The flavor's real engine decides `isValid` and `error`. The Rust core adds the
 * AST, the syntax features used, and warnings that point at the exact span a
 * flavor rejects or reads differently. `coreAgrees` reports whether the static
 * check reached the same verdict as the engine.
 */
export async function validatePattern(flavor, { pattern, flags = '' }) {
  const engine = await runEngine(flavor, { pattern, flags, target: '' });
  if (!FLAVORS.includes(flavor)) return engine;
  const core = JSON.parse(analyze_pattern(pattern, flavor, flags));
  return {
    flavor,
    isValid: engine.isValid,
    error: engine.error,
    ast: core.ast,
    features: core.features,
    warnings: core.warnings,
    coreAgrees: core.isValid === engine.isValid,
    metrics: engine.metrics,
  };
}

/** Translate `pattern` from `source` into every flavor and validate each. */
export async function validateAllFlavors({ pattern, source, flags = '' }) {
  const results = await Promise.all(planTranslations(pattern, source, flags).map(async (plan) => {
    if (plan.skipped) return { flavor: plan.flavor, skipped: true, reason: plan.skipped };
    const missing = unavailableBefore(plan.flavor);
    if (missing) return missing;
    const result = await validatePattern(plan.flavor, { pattern: plan.pattern, flags: plan.flags });
    return unavailableAfter(plan.flavor, result) ?? { ...result, pattern: plan.pattern, flags: plan.flags, translation: plan.translation };
  }));
  const ran = results.filter((r) => !r.skipped);
  return {
    source,
    pattern,
    results,
    validIn: ran.filter((r) => r.isValid).map((r) => r.flavor),
    invalidIn: ran.filter((r) => !r.isValid).map((r) => r.flavor),
    // The translator refused: the flavor has no equivalent for something the pattern uses.
    notExpressibleIn: results.filter((r) => r.skipped && !r.unavailable).map((r) => r.flavor),
    // The flavor's engine is not set up on this machine (see `urdt doctor`).
    unavailableIn: results.filter((r) => r.unavailable).map((r) => r.flavor),
  };
}

/**
 * Translate `pattern` from `source` into every flavor, keeping its meaning
 * under `flags`. Each plan carries the translated pattern plus the rewrites made
 * and any warnings, or the reason the flavor cannot express it.
 */
function planTranslations(pattern, source, flags = '') {
  if (!FLAVORS.includes(source)) {
    throw new Error(`unknown source flavor '${source}'`);
  }
  return FLAVORS.map((flavor) => {
    if (flavor === source) return { flavor, pattern, flags, translation: { rewrites: [], warnings: [] } };
    const translated = JSON.parse(transpile_pattern(pattern, source, flavor, flags));
    return translated.ok
      ? {
        flavor,
        pattern: translated.pattern,
        flags: translated.flags,
        // posix has no named groups; these name its numbered ones (see engines/posix).
        groupNames: translated.groupNames,
        translation: { rewrites: translated.rewrites, warnings: translated.warnings },
      }
      : { flavor, skipped: translated.error };
  });
}

/** Translate one pattern between two flavors. */
export function translatePattern(pattern, from, to, flags = '') {
  return JSON.parse(transpile_pattern(pattern, from, to, flags));
}

// Canonical form so key order inside groups does not count as a disagreement.
function canonicalMatches(matches) {
  return JSON.stringify(matches.map((m) => [
    m.value,
    m.index,
    Object.entries(m.groups ?? {}).sort(([a], [b]) => a.localeCompare(b)),
  ]));
}

function consensus(results) {
  const ran = results.filter((r) => !r.skipped);
  const valid = ran.filter((r) => r.isValid);
  return {
    ranFlavors: ran.map((r) => r.flavor),
    skippedFlavors: results.filter((r) => r.skipped).map((r) => r.flavor),
    // Skipped because the engine is not set up here, not because of the pattern.
    unavailableFlavors: results.filter((r) => r.unavailable).map((r) => r.flavor),
    agreeOnValidity: ran.every((r) => r.isValid === ran[0]?.isValid),
    agreeOnMatches: valid.length === ran.length && valid.every((r) => canonicalMatches(r.matches) === canonicalMatches(valid[0].matches)),
  };
}
