// Persistent helper processes: one long-lived process per helper engine.
//
// Protocol (line-delimited JSON): the helper writes {"ready":true} once it has
// started, then answers one request line with one reply line, in order.
//
// Time limits:
// - Startup has its own budget (STARTUP_TIMEOUT_MS) and never counts against
//   the match budget, because the clock starts only once the helper is ready.
// - Each match gets MATCH_TIMEOUT_MS. Engines with a native limit stop
//   themselves and keep running. The watchdog kills any helper still busy
//   WATCHDOG_GRACE_MS after the deadline (Python and Perl rely on it), and the
//   next request starts a fresh process.
import { spawn } from 'node:child_process';
import { performance } from 'node:perf_hooks';
import {
  MATCH_TIMEOUT_MS, STARTUP_TIMEOUT_MS, WATCHDOG_GRACE_MS,
  failure, timeoutFailure, unifiedResult,
} from './common.js';

class PersistentHelper {
  constructor({ flavor, command, args }) {
    this.flavor = flavor;
    this.command = command;
    this.args = args;
    this.proc = null;   // { child, ready, pending, buffer, stderrTail }
    this.queue = Promise.resolve();
  }

  /** Send one request; resolves to { body } | { timedOut } | { error }, plus elapsedMs. */
  request(payload, timeoutMs) {
    const run = () => this.#send(payload, timeoutMs);
    const result = this.queue.then(run, run);
    this.queue = result.catch(() => {});
    return result;
  }

  stop() {
    this.#kill();
  }

  #start() {
    const child = spawn(this.command, this.args, { stdio: ['pipe', 'pipe', 'pipe'] });
    // Idle helpers must not keep Node alive; in-flight requests hold a timer that does.
    child.unref();
    for (const stream of [child.stdin, child.stdout, child.stderr]) stream.unref?.();
    child.stdin.on('error', () => {}); // a dead helper is reported by 'exit'
    child.stdout.setEncoding('utf8');
    child.stderr.setEncoding('utf8');

    const proc = { child, pending: null, buffer: '', stderrTail: '' };
    proc.ready = new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        reject(new Error(`${this.command} did not start within ${STARTUP_TIMEOUT_MS}ms`));
        this.#kill(proc);
      }, STARTUP_TIMEOUT_MS);
      proc.onReady = () => { clearTimeout(timer); resolve(); };
      proc.onStartFailure = (message) => { clearTimeout(timer); reject(new Error(message)); };
    });
    proc.ready.catch(() => {}); // observed by #send

    child.stdout.on('data', (chunk) => {
      proc.buffer += chunk;
      let newline;
      while ((newline = proc.buffer.indexOf('\n')) >= 0) {
        const line = proc.buffer.slice(0, newline);
        proc.buffer = proc.buffer.slice(newline + 1);
        this.#onLine(proc, line);
      }
    });
    child.stderr.on('data', (chunk) => {
      proc.stderrTail = (proc.stderrTail + chunk).slice(-2000);
    });
    child.on('error', (err) => this.#onExit(proc, `could not start ${this.command}: ${err.message}`));
    child.on('exit', (code, signal) => {
      const detail = proc.stderrTail.trim().split('\n').filter((l) => !l.startsWith('Picked up')).slice(-3).join(' | ');
      this.#onExit(proc, `helper exited (${signal ?? `code ${code}`})${detail ? `: ${detail}` : ''}`);
    });

    this.proc = proc;
    return proc;
  }

  #onLine(proc, line) {
    if (!line.trim()) return;
    let message;
    try {
      message = JSON.parse(line);
    } catch {
      proc.pending?.settle({ error: `helper returned unreadable output: ${line.slice(0, 200)}` });
      return;
    }
    if (message.ready === true && !proc.isReady) {
      proc.isReady = true;
      proc.onReady();
      return;
    }
    proc.pending?.settle({ body: message });
  }

  #onExit(proc, message) {
    if (this.proc === proc) this.proc = null;
    if (!proc.isReady) proc.onStartFailure(message);
    proc.pending?.settle({ error: message });
  }

  #kill(proc = this.proc) {
    if (!proc) return;
    if (this.proc === proc) this.proc = null;
    proc.child.kill('SIGKILL');
  }

  async #send(payload, timeoutMs) {
    const proc = this.proc ?? this.#start();
    try {
      await proc.ready;
    } catch (err) {
      return { error: err.message, elapsedMs: 0 };
    }
    if (this.proc !== proc) return { error: 'helper stopped before the request was sent', elapsedMs: 0 };

    return new Promise((resolve) => {
      const started = performance.now();
      const finish = (outcome) => {
        clearTimeout(watchdog);
        proc.pending = null;
        resolve({ ...outcome, elapsedMs: performance.now() - started });
      };
      const watchdog = setTimeout(() => {
        this.#kill(proc);
        finish({ timedOut: true });
      }, timeoutMs + WATCHDOG_GRACE_MS);
      proc.pending = { settle: finish };
      proc.child.stdin.write(`${JSON.stringify({ ...payload, timeoutMs })}\n`);
    });
  }
}

const helpers = new Map();

function helperFor({ flavor, command, args }) {
  const key = `${flavor}\u0000${command}\u0000${args.join('\u0000')}`;
  if (!helpers.has(key)) helpers.set(key, new PersistentHelper({ flavor, command, args }));
  return helpers.get(key);
}

export async function runHelper({ flavor, command, args, pattern, flags, target, groupNames, timeoutMs = MATCH_TIMEOUT_MS }) {
  const payload = groupNames?.length ? { pattern, flags, target, groupNames } : { pattern, flags, target };
  const outcome = await helperFor({ flavor, command, args }).request(payload, timeoutMs);
  if (outcome.timedOut) return timeoutFailure(flavor, timeoutMs, outcome.elapsedMs);
  if (outcome.error) return failure(flavor, outcome.error, 0, outcome.elapsedMs);
  return unifiedResult(flavor, outcome.body, outcome.elapsedMs);
}

/** Stop every helper process (they also exit on their own when Node exits). */
export function stopHelpers() {
  for (const helper of helpers.values()) helper.stop();
}
