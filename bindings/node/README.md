# Tegas for Node

The `tegas` command's engine as a Node add-on: `check`, `checkAgainst`, `fmt`,
`tree`, `export`, `importFile` and `verify`. Signing is not here.
**Signatures are previews. Do not use them for real sign-offs.**

Not published to npm, and it needs no npm packages. Build it from the
repository (Node 18 or newer and Rust):

```sh
cd bindings/node
npm run build
```

```js
const tegas = require("./bindings/node");
const fs = require("node:fs");

const answer = tegas.check(fs.readFileSync("report.tegas"));
const pdf = tegas.export(fs.readFileSync("report.tegas"), "pdf").output;
```

`index.d.ts` lists the arguments. The calls block the thread until they end; use
a worker thread in a server. The library reads no files of its own: give
attachments, profiles, trusted lists and keys as arguments.

Test (after `cargo build -p tegas-cli` at the repository root):

```sh
npm test
```
