// Writes the gzip form of the two WebAssembly files, which is what the pages
// load and what a host serves. The same input and the same Node build give the
// same bytes: the header holds no time and no name, and its "operating system"
// byte is fixed.
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

for (const name of ["core", "engine"]) {
  const file = join(import.meta.dirname, "..", "src", "wasm", name, `${name}_bg.wasm`);
  const packed = gzipSync(readFileSync(file), { level: 9 });
  packed[9] = 255;
  // Not `.gz`: some servers, `vite preview` among them, take that name as a
  // transfer encoding and hand the page other bytes.
  writeFileSync(`${file}.gzip`, packed);
}
