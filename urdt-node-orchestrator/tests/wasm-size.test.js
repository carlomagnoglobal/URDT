// Spec (Rust engine §5): the production .wasm must stay strictly under 1.5MB.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const WASM = fileURLToPath(new URL('../native/urdt-wasm/urdt_core_rs_bg.wasm', import.meta.url));
const LIMIT_BYTES = 1.5 * 1024 * 1024;

test('WASM binary stays under the 1.5MB budget', () => {
  const { size } = statSync(WASM);
  assert.ok(size < LIMIT_BYTES, `urdt_core_rs_bg.wasm is ${size} bytes; budget is ${LIMIT_BYTES}`);
});
