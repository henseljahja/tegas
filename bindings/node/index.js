// Tegas documents from Node. The rules live in the Rust engine.
// Signatures are previews. Do not use them for real sign-offs.
"use strict";

class TegasError extends Error {}

const MODULE = "./wasm/tegas.js";
let wasm;

// A trap (a bug, or out of memory) leaves the module in an unknown state, so
// the next call loads a new one.
function run(request) {
  // For the random numbers; Node 18 has no global `crypto`.
  globalThis.crypto ??= require("node:crypto").webcrypto;
  wasm ??= require(MODULE);
  try {
    return wasm.call(request);
  } catch (error) {
    delete require.cache[require.resolve(MODULE)];
    wasm = undefined;
    throw new TegasError("Tegas failed inside. Please report the input that caused it", { cause: error });
  }
}

const encode = (content) =>
  content === undefined || content === null ? undefined : Buffer.from(content).toString("base64");
const map = (object, change) =>
  Object.fromEntries(Object.entries(object || {}).map(([k, v]) => [k, change(v)]));
const decode = (text) => Buffer.from(text, "base64");

function call(request) {
  const answer = JSON.parse(run(JSON.stringify(request)));
  if (answer["exit-code"] === 2) throw new TegasError(answer.error);
  return answer;
}

exports.TegasError = TegasError;

exports.check = (document, { attachments, baseline, profiles } = {}) =>
  call({
    op: "check",
    document: encode(document),
    attachments: map(attachments, encode),
    baseline: encode(baseline),
    profiles: map(profiles, encode),
  });

exports.checkAgainst = (schema, record, name, data, { profiles } = {}) =>
  call({
    op: "check",
    document: encode(schema),
    against: record,
    name,
    data: encode(data),
    profiles: map(profiles, encode),
  });

exports.fmt = (document) => call({ op: "fmt", document: encode(document) });

exports.tree = (document, { positions, profiles } = {}) =>
  call({ op: "tree", document: encode(document), positions, profiles: map(profiles, encode) });

exports.export = (document, to, options = {}) => {
  const answer = call({
    op: "export",
    document: encode(document),
    to,
    attachments: map(options.attachments, encode),
    baseline: encode(options.baseline),
    profiles: map(options.profiles, encode),
    themes: map(options.themes, encode),
    section: options.section,
    record: options.record,
    allow: options.allow,
    "tables-only": options.tablesOnly,
    "embed-source": options.embedSource,
  });
  if (answer.output !== null) answer.output = decode(answer.output);
  for (const item of answer.files || []) item.data = decode(item.data);
  return answer;
};

exports.importFile = (name, content, { title, useSource, themes } = {}) => {
  const answer = call({
    op: "import",
    name,
    file: encode(content),
    title,
    "use-source": useSource,
    themes: map(themes, encode),
  });
  answer.draft = decode(answer.draft);
  for (const item of answer.files) item.data = decode(item.data);
  return answer;
};

exports.verify = (sealed, options = {}) =>
  call({
    op: "verify",
    sealed: encode(sealed),
    "final-pdf": encode(options.finalPdf),
    trusted: encode(options.trusted),
    keys: encode(options.keys),
    newer: Object.entries(options.newer || {}).map(([name, data]) => ({
      name,
      data: encode(data),
    })),
    "expect-author": options.expectAuthor,
    "require-profile": options.requireProfile,
    roots: map(options.roots, (list) => list.map(encode)),
    // WebAssembly has no clock of its own.
    now: options.now ?? Math.floor(Date.now() / 1000),
  });
