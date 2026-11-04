// Shared definitions for every URDT matching engine.
import { fileURLToPath } from 'node:url';
import path from 'node:path';

export const FLAVORS = Object.freeze(['javascript', 'pcre2', 'perl', 'python', '.NET']);

// Canonical flags are i (ignore case), m (multiline), s (dot matches newline), x (extended).
// JavaScript has no extended mode, so x is rejected for it rather than silently ignored.
export const FLAG_SUPPORT = Object.freeze({
  javascript: new Set(['i', 'm', 's']),
  pcre2: new Set(['i', 'm', 's', 'x']),
  perl: new Set(['i', 'm', 's', 'x']),
  python: new Set(['i', 'm', 's', 'x']),
  '.NET': new Set(['i', 'm', 's', 'x']),
});

export const MAX_MATCHES = 10_000;
export const JS_TIMEOUT_MS = 200;        // spec: regex execution budget
export const PROCESS_TIMEOUT_MS = 5_000; // includes helper process startup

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
  };
}

export function failure(flavor, message, index = 0, executionTimeMs = 0) {
  return unifiedResult(flavor, { isValid: false, error: { message, index }, matches: [] }, executionTimeMs);
}

function round(ms) {
  return Number(ms.toFixed(3));
}
