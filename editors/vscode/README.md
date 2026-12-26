# Tegas for VS Code

[Tegas](https://github.com/straventa/tegas) is a strict text format for documents. A `.tegas` file reads like Markdown. Every value that matters has a type, and a program can check it.

The extension needs no other program and uses no network. It holds the core of Tegas as WebAssembly.

## What it does

- Syntax colours for `.tegas` files.
- Problems as you type, each with its code (such as `T1602`) and a message. The [rules](https://github.com/straventa/tegas/blob/main/spec/RULES.md) explain every code.
- A quick fix, `Make all safe fixes`, on a problem whose fix keeps the meaning. A problem whose fix could change the meaning is yours to solve.
- `Format Document` writes the standard form.
- `Tegas: Open Preview to the Side` shows the document as HTML. No script runs in the preview.
- `Tegas: New Document from a Sample` starts a new document. All names and numbers in the samples are made up.

A file that a document names, such as a picture, is looked for in the folder of the document. The name must be the same, also in upper and lower case. A symbolic link, to a file or to a folder, is not followed, so what it points to is not attached.

## Install

The extension is one `.vsix` file. In VS Code, run `Extensions: Install from VSIX...` and choose the file. Or in a terminal:

```sh
code --install-extension tegas-0.2.0.vsix
```

## Limits

- It checks and shows documents. It does not make PDF, Word or data files, and it does not sign. Use the `tegas` program or the web editor for that.
- It knows only the built-in profiles and styles, not your own files.
- The preview needs a document without errors.
- A file larger than 1 MB (1,000,000 bytes) is not checked while you type and has no preview. A message says so. `Format Document` still works.
- At most 1,000 problems are shown. A last entry says how many more there are.
- At most 500 named files are looked for in one document. The others show as not attached.
- A preview takes pictures of at most 5 MB each and 20 MB together, counted each time that they are shown.
- The preview has no fonts beyond the ones in its HTML. It says which font it replaces.
- A new, unsaved document has no folder, so every file that it names is reported as not attached (`T1704`).
- The safe fixes cannot run while a line has a syntax error.
- The quick fix makes every safe fix in the file, not only one.
- VS Code hides a byte order mark, so the warning `T1002` is not shown.
- It does not run in VS Code for the web.

## Build it

You need Rust, Node 24 and a copy of the repository.

```sh
cd editors/vscode
npm ci
npm run build      # the core as WebAssembly, and the samples
npm test           # tests without VS Code
npm run test:vscode  # tests in a VS Code that it downloads
npm run package    # tegas-0.2.0.vsix
```

## Licence

Apache 2.0. The names and logos are not part of the licence: see [TRADEMARKS.md](https://github.com/straventa/tegas/blob/main/TRADEMARKS.md).
