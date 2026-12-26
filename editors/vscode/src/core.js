/** The parts of the extension that do not need VS Code. */
"use strict";

const encoder = new TextEncoder();

/** A file from a stranger must not hang VS Code, so each of these has a limit.
 * The README names them. */
const limits = {
  /** Bytes of a text that is checked while you type. */
  text: 1_000_000,
  problems: 1000,
  /** Named files that are looked for. */
  names: 500,
  /** Bytes of one picture, and of all pictures together, in a preview. */
  picture: 5_000_000,
  pictures: 20_000_000,
};

/** Only the bytes of pictures go into a preview. */
const picture = /\.(png|jpe?g|gif|webp)$/i;

const tooLargeToCheck = (text) => text.length > limits.text || Buffer.byteLength(text) > limits.text;

/** The core of Tegas as WebAssembly, loaded when it is first needed. */
const load = () => require("../dist/core/tegas.js");

/** The entries of a folder, as `readDirectory` of VS Code gives them, as
 * `[name, isFile, isFolder]`. File is 1 and Folder is 2. A symbolic link also
 * has the bit 64, so it is neither: a link is never followed. */
const entries = (list) => list.map(([name, type]) => [name, type === 1, type === 2]);

/** Gives `has(name)`: whether `name` is a file under exactly this name, case
 * included, and under no other case of it, as `tegas check` asks. `list` gives
 * the `[name, isFile, isFolder]` entries of the folder at a list of parts below
 * the document. Each folder is listed once, so make a new one for each check. */
function finder(list) {
  const folders = new Map();
  const index = async (parts) => {
    const alike = new Map();
    for (const entry of await list(parts).catch(() => [])) {
      const key = entry[0].toLowerCase();
      // Two entries that differ only by case: neither counts.
      alike.set(key, alike.has(key) ? null : entry);
    }
    return alike;
  };
  return async (name) => {
    const parts = name.split("/");
    for (let n = 0; n < parts.length; n += 1) {
      const key = parts.slice(0, n).join("/");
      if (!folders.has(key)) folders.set(key, index(parts.slice(0, n)));
      const [entry, isFile, isFolder] = (await folders.get(key)).get(parts[n].toLowerCase()) ?? [];
      if (entry !== parts[n] || !(n < parts.length - 1 ? isFolder : isFile)) return false;
    }
    return true;
  };
}

/** The diagnostics of a text, and the files it names that are there. Gives
 * nothing as soon as `stale` says that the text is no longer wanted. `skipped`
 * counts the names over the limit, which are not looked for. */
async function check(core, text, has, stale = () => false) {
  const source = encoder.encode(text);
  let result = JSON.parse(core.check(source, ""));
  const skipped = Math.max(0, result.files.length - limits.names);
  const found = [];
  for (const name of result.files.slice(0, limits.names)) {
    if (stale()) return undefined;
    if (await has(name)) found.push(name);
  }
  if (stale()) return undefined;
  if (found.length) result = JSON.parse(core.check(source, found.join("\n")));
  return { diagnostics: result.diagnostics, errors: result.errors, found, skipped };
}

/** Gives the places in `line` of the columns of the core, which counts
 * characters from 1. VS Code counts UTF-16 units from 0. */
function columns(line) {
  const at = [0];
  for (const character of line) at.push(at[at.length - 1] + character.length);
  return (column) => at[Math.min(column, at.length) - 1];
}

/** The problems to show, each with its line and its place in it, and how many
 * are not shown. `lineCount` and `lineText(n)` describe the text, from 0. */
function shown(diagnostics, lineCount, lineText) {
  const lines = new Map();
  const problems = diagnostics.slice(0, limits.problems).map((d) => {
    const line = Math.min(d.line, lineCount) - 1;
    let of = lines.get(line);
    if (!of) {
      const text = lineText(line);
      lines.set(line, (of = { length: text.length, offset: columns(text) }));
    }
    let start = of.offset(d.column);
    // A problem after the last character marks that character.
    if (start === of.length && start > 0) start -= 1;
    return { d, line, start, end: of.length };
  });
  return { problems, hidden: diagnostics.length - problems.length };
}

/** How often each path is an image of the text. The preview holds a picture
 * once for each. The core reads each line in the form NFC, so a path that is
 * written with other characters can be the same path. */
function images(text) {
  const uses = new Map();
  for (let line of text.normalize("NFC").split("\n")) {
    line = line.trimEnd();
    const at = line.lastIndexOf("](");
    if (at < 0 || !line.endsWith(")") || !line.includes("![")) continue;
    const path = line.slice(at + 2, -1);
    uses.set(path, (uses.get(path) ?? 0) + 1);
  }
  return uses;
}

/** The files that a preview needs: the bytes of the pictures, and nothing of
 * other files. Gives a `message` in place of them if a picture, or their sum,
 * is too large. `size` is asked before `read`. */
async function attached(names, text, size, read) {
  const uses = images(text);
  const files = new Map();
  const megabytes = (bytes) => `${bytes / 1_000_000} MB`;
  let total = 0;
  for (const name of names) {
    if (!picture.test(name)) {
      files.set(name, new Uint8Array());
      continue;
    }
    const bytes = await size(name);
    if (bytes > limits.picture) {
      return { message: `No preview: the picture ${name} is larger than ${megabytes(limits.picture)}. Use a smaller one.` };
    }
    total += bytes * (uses.get(name) ?? 1);
    if (total > limits.pictures) {
      return { message: `No preview: the pictures are larger than ${megabytes(limits.pictures)} together. Use smaller ones.` };
    }
    files.set(name, await read(name));
  }
  return { files };
}

/** Gives a function that calls `run(key)`, never twice at once for one key.
 * Calls while it runs make it run once more after. */
function oneAtATime(run) {
  const jobs = new Map();
  return (key) => {
    let job = jobs.get(key);
    if (job) {
      job.again = true;
      return job.done;
    }
    jobs.set(key, (job = { again: false }));
    job.done = (async () => {
      try {
        do {
          job.again = false;
          // A run that failed does not take the next one with it.
          await run(key).catch((error) => {
            if (!job.again) throw error;
          });
        } while (job.again);
      } finally {
        jobs.delete(key);
      }
    })();
    return job.done;
  };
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

module.exports = {
  limits,
  tooLargeToCheck,
  load,
  entries,
  finder,
  check,
  columns,
  shown,
  attached,
  oneAtATime,
  why,
  format,
  messagePage,
  preview,
};
