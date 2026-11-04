// Runs a helper engine as a child process: one JSON request on stdin,
// one JSON reply on stdout. A helper that hangs is killed at the deadline.
import { spawn } from 'node:child_process';
import { performance } from 'node:perf_hooks';
import { PROCESS_TIMEOUT_MS, failure, unifiedResult } from './common.js';

export function runHelper({ flavor, command, args, pattern, flags, target, timeoutMs = PROCESS_TIMEOUT_MS }) {
  const started = performance.now();
  const elapsed = () => performance.now() - started;

  return new Promise((resolve) => {
    let stdout = '';
    let stderr = '';
    let settled = false;
    const child = spawn(command, args, { stdio: ['pipe', 'pipe', 'pipe'] });

    const finish = (result) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve(result);
    };
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      finish(failure(flavor, `helper exceeded ${timeoutMs}ms and was stopped`, 0, elapsed()));
    }, timeoutMs);

    child.stdout.on('data', (chunk) => { stdout += chunk; });
    child.stderr.on('data', (chunk) => { stderr += chunk; });
    child.on('error', (err) => finish(failure(flavor, `could not start ${command}: ${err.message}`, 0, elapsed())));
    child.on('close', (code) => {
      if (code !== 0) {
        return finish(failure(flavor, `helper exited with code ${code}: ${stderr.trim()}`, 0, elapsed()));
      }
      try {
        finish(unifiedResult(flavor, JSON.parse(stdout), elapsed()));
      } catch {
        finish(failure(flavor, `helper returned unreadable output: ${stdout.slice(0, 200)}`, 0, elapsed()));
      }
    });

    child.stdin.end(JSON.stringify({ pattern, flags, target }));
  });
}
