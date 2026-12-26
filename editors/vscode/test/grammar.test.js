/** Colours two samples with the grammar, as VS Code does. */
"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const textmate = require("vscode-textmate");
const oniguruma = require("vscode-oniguruma");

const grammarFile = path.join(__dirname, "..", "tegas.tmLanguage.json");

async function load() {
  await oniguruma.loadWASM(fs.readFileSync(require.resolve("vscode-oniguruma/release/onig.wasm")));
  const registry = new textmate.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: (patterns) => new oniguruma.OnigScanner(patterns),
      createOnigString: (text) => new oniguruma.OnigString(text),
    }),
    loadGrammar: async () => textmate.parseRawGrammar(fs.readFileSync(grammarFile, "utf8"), grammarFile),
  });
  return registry.loadGrammar("text.tegas");
}

const loaded = load();

/** Gives `scopes(line, part)`: the scopes where `part` starts in the first line
 * of the sample that is `line`. Needs `npm run build`. */
async function colour(file) {
  const grammar = await loaded;
  const lines = fs.readFileSync(path.join(__dirname, "..", "dist", "samples", file), "utf8").split("\n");
  let state = textmate.INITIAL;
  const tokens = lines.map((line) => {
    const made = grammar.tokenizeLine(line, state);
    state = made.ruleStack;
    return made.tokens;
  });
  return (start, part) => {
    const n = lines.findIndex((line) => line.startsWith(start));
    assert.ok(n >= 0, start);
    const at = lines[n].indexOf(part);
    assert.ok(at >= 0, part);
    return tokens[n].find((t) => t.startIndex <= at && at < t.endIndex).scopes;
  };
}

const has = (scopes, wanted) => assert.ok(scopes.includes(wanted), `${wanted} not in ${scopes.join(" ")}`);

test("the colours of an invoice: front matter, a heading and a table", async () => {
  const at = await colour("invoice-network-en.tegas");
  has(at("---", "---"), "punctuation.definition.front-matter.tegas");
  has(at("title:", "title"), "entity.name.tag.tegas");
  has(at("title:", "Commercial"), "string.unquoted.tegas");
  has(at("total:", "USD"), "meta.front-matter.tegas");
  has(at("## Items", "##"), "punctuation.definition.heading.tegas");
  has(at("## Items", "Items"), "markup.heading.tegas");
  has(at("## Items", "{#items}"), "storage.type.tegas");
  assert.ok(!at("## Items", "Items").includes("meta.front-matter.tegas"));
  has(at("| Kind", "|"), "punctuation.separator.table.tegas");
  has(at("| Kind", "{enum"), "storage.type.tegas");
  has(at("|---", "|---"), "punctuation.separator.table.tegas");
  has(at("| [Subtotal]", "Subtotal"), "string.other.value.tegas");
  has(at("| [Subtotal]", "{subtotal}"), "storage.type.tegas");
});

test("the colours of a test report: a typed value and inline marks", async () => {
  const at = await colour("uat-payment-page-en.tegas");
  has(at("| UAT-02", "IDR"), "string.other.value.tegas");
  has(at("| UAT-02", "{money}"), "storage.type.tegas");
  has(at("| UAT-02", "[IDR"), "punctuation.definition.value.tegas");
  has(at("| UAT-02", "*Paid*"), "markup.italic.tegas");
  has(at("| UAT-05", "`Error"), "markup.inline.raw.tegas");
  has(at("- Card", "-"), "punctuation.definition.list.tegas");
  has(at("The client may", "{ref}"), "storage.type.tegas");
});
