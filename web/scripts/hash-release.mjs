// Prints the SHA-256 of every released file, so that a host or a signer can
// compare what a server gives with the release. Run after `npm run build`.
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";

const folder = process.argv[2] ?? join(import.meta.dirname, "..", "dist", "app");
const files = readdirSync(folder, { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile())
  .map((entry) => relative(folder, join(entry.parentPath, entry.name)).split(sep).join("/"))
  // The settings belong to the host and differ on purpose. A host that reads
  // `_headers` does not serve it.
  .filter((name) => name !== "tegas-settings.json" && name !== "_headers")
  .sort();
if (!files.length) throw new Error(`no files in ${folder}: run npm run build first`);
for (const name of files) {
  const hash = createHash("sha256").update(readFileSync(join(folder, name))).digest("hex");
  console.log(`${hash}  ${name}`);
}
