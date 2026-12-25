// Shared definitions for every URDT matching engine.
import { fileURLToPath } from 'node:url';
import path from 'node:path';

export const FLAVORS = Object.freeze(['javascript', 'pcre2', 'perl', 'python', '.NET', 'java', 'ruby', 'go', 'rust', 'posix', 'cpp', 'icu', 'emacs']);

// Canonical flags are i (ignore case), m (multiline), s (dot matches newline), x (extended).
// JavaScript has no extended mode, so x is rejected for it rather than silently ignored.
export const FLAG_SUPPORT = Object.freeze({
  javascript: new Set(['i', 'm', 's']),
  pcre2: new Set(['i', 'm', 's', 'x']),
  perl: new Set(['i', 'm', 's', 'x']),
  python: new Set(['i', 'm', 's', 'x']),
  '.NET': new Set(['i', 'm', 's', 'x']),
  java: new Set(['i', 'm', 's', 'x']),
  // Ruby's ^ and $ are always line-based, so m has no meaning there and is rejected.
  ruby: new Set(['i', 's', 'x']),
  // Go's RE2 has no extended (x) mode.
  go: new Set(['i', 'm', 's']),
  rust: new Set(['i', 'm', 's', 'x']),
  // POSIX ERE (regcomp): i is REG_ICASE, m is REG_NEWLINE. Without m, . matches
  // a newline too, so there is no s; and there is no x.
  posix: new Set(['i', 'm']),
  // C++ std::regex (ECMAScript grammar): icase and multiline only.
  cpp: new Set(['i', 'm']),
  // ICU (uregex): UREGEX_CASE_INSENSITIVE, MULTILINE, DOTALL and COMMENTS.
  icu: new Set(['i', 'm', 's', 'x']),
  // Emacs: only case folding. Its ^ and $ always match at line breaks, its .
  // never matches a newline, and it has no extended mode.
  emacs: new Set(['i']),
});

export const MAX_MATCHES = 10_000;
// Spec: every match gets a 200ms execution budget, on every engine.
export const MATCH_TIMEOUT_MS = 200;
// Helper processes are started once and reused, so startup is budgeted
// separately and never counts against MATCH_TIMEOUT_MS.
export const STARTUP_TIMEOUT_MS = 15_000;
// Engines with their own limit (.NET, Java, Ruby, ICU, PCRE2) stop at the deadline
// and keep running. The watchdog kills any helper still busy this long after it.
export const WATCHDOG_GRACE_MS = 50;

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
export const ENGINE_DIR = path.join(ROOT, 'engines');

export function checkFlags(flavor, flags) {
  for (const flag of flags) {
    if (!FLAG_SUPPORT[flavor].has(flag)) {
      return `flag '${flag}' is not supported by ${flavor}`;
    }
  }
  return null;
}

export function unifiedResult(flavor, body, executionTimeMs) {
  return {
    flavor,
    isValid: body.isValid,
    error: body.error ?? null,
    metrics: { executionTimeMs: round(executionTimeMs) },
    matches: body.matches ?? [],
    truncated: Boolean(body.truncated),
    timedOut: Boolean(body.timedOut),
  };
}

// Errors that are not about a place in the pattern (bad flags, timeouts,
// helper failures) carry index 0 with indexSource "none".
export function failure(flavor, message, index = 0, executionTimeMs = 0) {
  return unifiedResult(flavor, { isValid: false, error: { message, index, indexSource: 'none' }, matches: [] }, executionTimeMs);
}

export function timeoutFailure(flavor, timeoutMs, executionTimeMs) {
  return unifiedResult(flavor, {
    isValid: false,
    error: { message: `execution exceeded ${timeoutMs}ms (possible catastrophic backtracking)`, index: 0, indexSource: 'none' },
    matches: [],
    timedOut: true,
  }, executionTimeMs);
}

function round(ms) {
  return Number(ms.toFixed(3));
}
