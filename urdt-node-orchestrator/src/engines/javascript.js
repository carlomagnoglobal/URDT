// JavaScript engine: Node's own RegExp (V8), run in a worker thread so a
// runaway pattern can be stopped after MATCH_TIMEOUT_MS.
import { Worker } from 'node:worker_threads';
import { performance } from 'node:perf_hooks';
import { MAX_MATCHES, MATCH_TIMEOUT_MS, STARTUP_TIMEOUT_MS, checkFlags, failure, timeoutFailure, unifiedResult } from './common.js';

const WORKER_SOURCE = `
(function run() {
const { parentPort, workerData } = require('node:worker_threads');
parentPort.postMessage({ started: true });
const { pattern, flags, target, max } = workerData;
let re;
try {
  re = new RegExp(pattern, flags + 'g');
} catch (err) {
  // V8 reports no error position; the orchestrator fills one in from the core parser.
  parentPort.postMessage({ isValid: false, error: { message: err.message, index: null }, matches: [] });
  return;
}
const matches = [];
let truncated = false;
let m;
while ((m = re.exec(target)) !== null) {
  if (matches.length === max) { truncated = true; break; }
  const groups = {};
  if (m.groups) for (const [name, value] of Object.entries(m.groups)) groups[name] = value ?? null;
  matches.push({ value: m[0], index: m.index, groups });
  if (m[0] === '') re.lastIndex++;
}
parentPort.postMessage({ isValid: true, error: null, matches, truncated });
})();
`;

export function runJavaScript(pattern, flags, target, { timeoutMs = MATCH_TIMEOUT_MS } = {}) {
  const flagError = checkFlags('javascript', flags);
  if (flagError) return Promise.resolve(failure('javascript', flagError));

  const started = performance.now();
  return new Promise((resolve) => {
    const worker = new Worker(WORKER_SOURCE, {
      eval: true,
      // Don't inherit flags such as --input-type=module, which would parse
      // this CommonJS source as an ES module and break `require`.
      execArgv: [],
      workerData: { pattern, flags, target, max: MAX_MATCHES },
    });
    let matchStarted = started;
    const elapsed = () => performance.now() - matchStarted;
    let timer = null;
    const finish = (result) => {
      clearTimeout(timer);
      clearTimeout(startup);
      resolve(result);
      worker.terminate();
    };
    // Booting a worker can take tens of milliseconds, more under load. Like the
    // helper processes, that startup has its own budget, and the match clock
    // starts only once the worker is running.
    const startup = setTimeout(() => finish(failure('javascript', `worker did not start within ${STARTUP_TIMEOUT_MS}ms`)), STARTUP_TIMEOUT_MS);

    worker.on('message', (message) => {
      if (message.started) {
        clearTimeout(startup);
        matchStarted = performance.now();
        timer = setTimeout(() => finish(timeoutFailure('javascript', timeoutMs, elapsed())), timeoutMs);
        return;
      }
      finish(unifiedResult('javascript', message, elapsed()));
    });
    worker.once('error', (err) => finish(failure('javascript', err.message, 0, elapsed())));
  });
}
