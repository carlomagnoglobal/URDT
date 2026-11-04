// Spec §5.1: the orchestrator accepts a standard JSON request as well as CLI
// flags. A request (or an array of them) maps onto the same engine calls.
//
//   { "pattern": "(?<y>\\d{4})", "flags": "i", "targetText": "in 2024",
//     "flavor": "python" | "all" | ..., "source": "javascript",
//     "mode": "match" | "validate" | "explain", "timeoutMs": 200 }
//
// `targetText` is the spec's name; `target` is accepted too.
import { FLAVORS, MATCH_TIMEOUT_MS } from './engines/common.js';
import { runEngine, runAllFlavors, validatePattern, validateAllFlavors } from './engines/index.js';
import { explainPattern, renderExplanation } from './explain.js';

const MODES = ['match', 'validate', 'explain'];

function rejected(request, message) {
  const flavor = typeof request?.flavor === 'string' ? request.flavor : null;
  return {
    flavor,
    isValid: false,
    error: { message: `invalid request: ${message}`, index: 0, indexSource: 'none' },
    metrics: { executionTimeMs: 0 },
    matches: [],
    truncated: false,
    timedOut: false,
  };
}

/** Check a request and fill in defaults. Returns { request } or { problem }. */
export function normalizeRequest(raw) {
  if (raw === null || typeof raw !== 'object' || Array.isArray(raw)) {
    return { problem: 'a request must be a JSON object' };
  }
  const mode = raw.mode ?? 'match';
  if (!MODES.includes(mode)) return { problem: `mode must be one of ${MODES.join(', ')}` };
  if (typeof raw.pattern !== 'string') return { problem: '"pattern" must be a string' };

  const target = raw.targetText ?? raw.target;
  if (mode === 'match' && typeof target !== 'string') {
    return { problem: '"targetText" must be a string (or use "mode": "validate" or "explain")' };
  }
  if (target !== undefined && typeof target !== 'string') return { problem: '"targetText" must be a string' };

  const flags = raw.flags ?? '';
  if (typeof flags !== 'string') return { problem: '"flags" must be a string' };

  const flavor = raw.flavor ?? 'javascript';
  if (flavor !== 'all' && !FLAVORS.includes(flavor)) {
    return { problem: `"flavor" must be one of ${FLAVORS.join(', ')}, all` };
  }
  const source = raw.source ?? 'javascript';
  if (!FLAVORS.includes(source)) return { problem: `"source" must be one of ${FLAVORS.join(', ')}` };

  const timeoutMs = raw.timeoutMs ?? MATCH_TIMEOUT_MS;
  if (!Number.isInteger(timeoutMs) || timeoutMs <= 0) return { problem: '"timeoutMs" must be a positive integer' };

  return { request: { mode, pattern: raw.pattern, target, flags, flavor, source, timeoutMs } };
}

/** Run one request. Never throws: a malformed request returns an invalid result. */
export async function handleRequest(raw) {
  const { request, problem } = normalizeRequest(raw);
  if (problem) return rejected(raw, problem);
  const { mode, pattern, target, flags, flavor, source, timeoutMs } = request;
  if (mode === 'explain') {
    // "all" explains the pattern as its source flavor reads it.
    const explanation = explainPattern(pattern, flavor === 'all' ? source : flavor, flags);
    return { ...explanation, text: renderExplanation(explanation) };
  }
  if (mode === 'validate') {
    return flavor === 'all'
      ? validateAllFlavors({ pattern, source, flags })
      : validatePattern(flavor, { pattern, flags });
  }
  return flavor === 'all'
    ? runAllFlavors({ pattern, source, flags, target, timeoutMs })
    : runEngine(flavor, { pattern, flags, target, timeoutMs });
}

/** A single request gives a single result; an array gives an array, in order. */
export async function handleRequests(input) {
  if (Array.isArray(input)) {
    const results = [];
    for (const item of input) results.push(await handleRequest(item));
    return results;
  }
  return handleRequest(input);
}
