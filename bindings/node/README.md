# Tegas for Node

The `tegas` command's engine, as WebAssembly, for Node 18 or newer: `check`,
`checkAgainst`, `fmt`, `tree`, `export`, `importFile` and `verify`. One package
for every system, with no native add-on and no npm packages. Signing is not here.
**Signatures are previews. Do not use them for real sign-offs.**

Each [release](https://github.com/straventa/tegas/releases) holds the package as
a `.tgz` file (`npm install ./tegas-VERSION.tgz`). From npm, once it is published
there: `npm install tegas`. To build it from the repository (Node and Rust):

```sh
cd bindings/node
npm run build
```

```js
const tegas = require("tegas");
const fs = require("node:fs");

const answer = tegas.check(fs.readFileSync("report.tegas"));
const pdf = tegas.export(fs.readFileSync("report.tegas"), "pdf").output;
```

A request is one JavaScript string, and V8 holds at most about 512 MiB in one.
WebAssembly holds at most 4 GiB, and does not give memory back before the
process ends. So `verify` cannot take the very largest files together (for
example a 100 MiB sealed file, a 200 MiB final PDF and 100 MiB of newer files).
Use the command for those. A call that fails inside throws `TegasError`, and the
next call starts afresh.

`index.d.ts` lists the arguments. The calls block the thread until they end; use
a worker thread in a server. The library reads no files of its own: give
attachments, profiles, trusted lists and keys as arguments.

Test (after `cargo build -p tegas-cli` at the repository root):

```sh
npm test
```
