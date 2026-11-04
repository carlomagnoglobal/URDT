// Runs the PCRE2 helper (urdt-pcre2.wasm) through Node's built-in WASI.
// stdin and stdout pass straight through, so the helper speaks the same
// line-delimited JSON protocol as every other URDT engine helper.
import { readFile } from 'node:fs/promises';
import { WASI } from 'node:wasi';

const wasi = new WASI({ version: 'preview1', args: ['urdt-pcre2'], env: {}, returnOnExit: true });
const module = await WebAssembly.compile(await readFile(new URL('./urdt-pcre2.wasm', import.meta.url)));
const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
process.exitCode = wasi.start(instance);
