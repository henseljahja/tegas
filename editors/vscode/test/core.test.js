"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const tegas = require("../src/core.js");

// Needs `npm run build`.
const core = tegas.load();
const samples = path.join(__dirname, "..", "dist", "samples");
const read = (file) => fs.readFileSync(path.join(samples, file), "utf8");
const list = require("../dist/samples/samples.json");
const invoice = read("invoice-network-en.tegas");
const uat = read("uat-payment-page-en.tegas");
const codes = (result) => result.diagnostics.map((d) => d.code);
const all = async () => true;
const none = async () => false;

test("every sample has no errors when its files are there", async () => {
  for (const { file } of list) {
    assert.deepEqual((await tegas.check(core, read(file), all)).diagnostics, [], file);
  }
});

test("a named file that is not there is T1704", async () => {
  const result = await tegas.check(core, uat, async (name) => name !== "login.png");
  assert.deepEqual([...new Set(codes(result))], ["T1704"]);
  assert.ok(!result.found.includes("login.png") && result.found.includes("refund.png"));
  assert.ok(codes(await tegas.check(core, uat, none)).includes("T1704"));
});

test("a wrong total is T1602", async () => {
  const broken = invoice.replace("USD -250", "USD -251");
  assert.notEqual(broken, invoice);
  const result = await tegas.check(core, broken, none);
  assert.deepEqual(codes(result), ["T1602"]);
  assert.ok(result.errors > 0);
});

test("format makes the safe fixes, and refuses a syntax error", async () => {
  const spaced = invoice.replace("## Payment {#payment}", "## Payment {#payment}  ");
  assert.deepEqual((await tegas.check(core, spaced, none)).diagnostics.map((d) => [d.code, d.fix]), [["T1006", "safe"]]);
  assert.equal(tegas.format(core, spaced), invoice);
  assert.equal(tegas.format(core, invoice.replaceAll("\n", "\r\n")), invoice);
  assert.throws(() => tegas.format(core, "no front matter [\n"), (error) => tegas.why(error).includes("syntax error"));
});

test("a column counts characters and VS Code counts UTF-16 units", () => {
  assert.equal(tegas.offset("abc", 1), 0);
  assert.equal(tegas.offset("a😀b", 3), 3);
  assert.equal(tegas.offset("ab", 9), 2);
});

test("a file is there only under exactly its name", async () => {
  const folders = {
    "": [["a.png", true, false], ["Two.log", true, false], ["two.log", true, false], ["sub", false, true]],
    sub: [["b.png", true, false]],
  };
  const has = (name) => tegas.exists(async (parts) => folders[parts.join("/")] ?? [], name);
  assert.equal(await has("a.png"), true);
  assert.equal(await has("sub/b.png"), true);
  for (const name of ["A.png", "two.log", "sub", "a.png/x", "sub/c.png", "../a.png"]) {
    assert.equal(await has(name), false, name);
  }
});

test("the preview allows no script and takes no tag from the text", () => {
  const hostile = invoice.replace("Pay by bank transfer", "Pay \\<script>alert(1)\\</script> by bank transfer");
  const html = tegas.preview(core, hostile, new Map());
  assert.match(html, /Content-Security-Policy" content="default-src 'none'; style-src/);
  assert.match(html, /&lt;script&gt;/);
  assert.doesNotMatch(html, /<script/i);
});

test("the preview holds the pictures, or says why there is no preview", () => {
  const guide = read("user-guide-invoice-en.tegas");
  const png = fs.readFileSync(path.join(__dirname, "../../../web/src/examples/new-invoice.png"));
  assert.match(tegas.preview(core, guide, new Map([["new-invoice.png", png]])), /src="data:image\/png;base64,/);
  const without = tegas.preview(core, guide, new Map());
  assert.match(without, /default-src 'none'/);
  assert.match(without, /The document has errors/);
});
