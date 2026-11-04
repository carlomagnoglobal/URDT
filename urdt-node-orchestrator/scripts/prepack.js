// Runs before `npm pack` / `npm publish`. The package ships the built WASM core,
// so refuse to pack without it.
//
// wasm-pack writes a .gitignore containing "*" into its output folder, and npm
// honors nested .gitignore files even for paths listed in "files", which would
// silently drop the core from the package. An .npmignore in the same folder
// takes precedence, so write one on every pack (wasm-pack regenerates the
// folder on each build).
import { existsSync, writeFileSync } from 'node:fs';

const dir = new URL('../native/urdt-wasm/', import.meta.url);
const required = ['urdt_core_rs.js', 'urdt_core_rs_bg.wasm', 'package.json'];
const missing = required.filter((f) => !existsSync(new URL(f, dir)));
if (missing.length) {
  console.error(`Cannot pack: the WASM core is not built (missing ${missing.join(', ')}). Run ../setup.sh first.`);
  process.exit(1);
}
writeFileSync(new URL('.npmignore', dir), '# Written by scripts/prepack.js so npm packs the WASM core (see there).\n');
