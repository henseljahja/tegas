// Runs the wasm32-unknown-unknown build and writes each output to a folder.
// No bindings: every import throws if it is called.
import { readFileSync, writeFileSync } from 'node:fs';
const [file, out] = process.argv.slice(2);
const module = await WebAssembly.compile(readFileSync(file));
const imports = {};
for (const { module: m, name } of WebAssembly.Module.imports(module)) {
  imports[m] ??= {};
  imports[m][name] = () => { throw new Error(`import called: ${m}.${name}`); };
}
const { exports } = await WebAssembly.instantiate(module, imports);
for (let i = 0; ; i++) {
  const n = exports.render_case(i);
  if (!n) break;
  writeFileSync(`${out}/${i}`, new Uint8Array(exports.memory.buffer, exports.out_ptr(), n));
}
