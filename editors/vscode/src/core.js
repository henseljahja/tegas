/** The parts of the extension that do not need VS Code. */
"use strict";

const encoder = new TextEncoder();

/** The core of Tegas as WebAssembly, loaded when it is first needed. */
const load = () => require("../dist/core/tegas.js");

/** Whether `name` is a file under exactly this name, case included, and under no
 * other case of it, as `tegas check` asks. `list` gives the `[name, isFile,
 * isFolder]` entries of the folder at a list of parts below the document. */
async function exists(list, name) {
  const parts = name.split("/");
  for (let n = 0; n < parts.length; n += 1) {
    const entries = await list(parts.slice(0, n)).catch(() => []);
    const wanted = parts[n].toLowerCase();
    const alike = entries.filter(([entry]) => entry.toLowerCase() === wanted);
    const [entry, isFile, isFolder] = alike[0] ?? [];
    if (alike.length !== 1 || entry !== parts[n] || !(n < parts.length - 1 ? isFolder : isFile)) return false;
  }
  return true;
}

/** The diagnostics of a text, and the files it names that are there. */
async function check(core, text, has) {
  const source = encoder.encode(text);
  let result = JSON.parse(core.check(source, ""));
  const found = [];
  for (const name of result.files) {
    if (await has(name)) found.push(name);
  }
  if (found.length) result = JSON.parse(core.check(source, found.join("\n")));
  return { diagnostics: result.diagnostics, errors: result.errors, found };
}

/** The place in `line` of a column of the core, which counts characters from 1.
 * VS Code counts UTF-16 units from 0. */
function offset(line, column) {
  return Array.from(line).slice(0, column - 1).join("").length;
}

/** What an error of the core says. */
function why(error) {
  try {
    return JSON.parse(error).message;
  } catch {
    return String(error.message ?? error);
  }
}

/** The text in standard form, which has every safe fix. Throws while a line has
 * a syntax error. */
function format(core, text) {
  return core.format(encoder.encode(text));
}

const escape = (text) => text.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);

/** A page that only holds a message. */
function messagePage(message) {
  return (
    `<!doctype html><html lang="en"><head><meta charset="utf-8">` +
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'"></head>` +
    `<body><p>${escape(message)}</p></body></html>`
  );
}

/** The HTML of the core for a text without errors. It carries its own content
 * security policy. `files` maps each attached name to its bytes. */
function preview(core, text, files) {
  const made = new core.Preview();
  try {
    for (const [name, bytes] of files) made.attach(name, bytes);
    const source = encoder.encode(text);
    const html = made.html(source);
    // Never another font in silence.
    const left = made.left_out(source).split("\n").filter(Boolean);
    if (!left.length) return html;
    const note = `<p>This preview shows another font in place of: ${escape(left.join(", "))}.</p>`;
    return html.replace("<body>", () => `<body>\n${note}`);
  } catch (error) {
    return messagePage(why(error));
  } finally {
    made.free();
  }
}

module.exports = { load, exists, check, offset, why, format, messagePage, preview };
