// Drive the wasm32-unknown-unknown build. No bindings: imports are stubbed.
import { readFileSync, writeFileSync } from 'node:fs';
import { randomFillSync } from 'node:crypto';
const [file, out] = process.argv.slice(2);
const module = await WebAssembly.compile(readFileSync(file));
const imports = {};
let memory;
const asked = WebAssembly.Module.imports(module);
for (const { module: m, name } of asked) {
  imports[m] ??= {};
  imports[m][name] = () => { throw new Error(`import called: ${m}.${name}`); };
}
writeFileSync(`${out}/unknown/imports.txt`, asked.map(i => `${i.module}.${i.name}\n`).join(''));
const cases = readFileSync(`${out}/cases.txt`, 'utf8').trim().split('\n');
for (let i = 0; i < cases.length; i++) {
  // A new instance per case, so a trap cannot spoil the next one.
  const { exports } = await WebAssembly.instantiate(module, imports);
  memory = exports.memory;
  try {
    const n = exports.render_case(i);
    if (n) writeFileSync(`${out}/unknown/${i}.pdf`, new Uint8Array(memory.buffer, exports.out_ptr(), n));
  } catch (e) {
    writeFileSync(`${out}/unknown/${i}.err`, `${e.message}\n`);
  }
}
