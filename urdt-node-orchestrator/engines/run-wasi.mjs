// Runs a WebAssembly engine helper (PCRE2, Go) through Node's built-in WASI:
//   node --no-warnings run-wasi.mjs <helper.wasm>
// stdin and stdout pass straight through, so the helper speaks the same
// line-delimited JSON protocol as every other URDT engine helper.
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { WASI } from 'node:wasi';

const file = process.argv[2];
const wasi = new WASI({ version: 'preview1', args: [path.basename(file, '.wasm')], env: {}, returnOnExit: true });
const module = await WebAssembly.compile(await readFile(file));
const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
process.exitCode = wasi.start(instance);
