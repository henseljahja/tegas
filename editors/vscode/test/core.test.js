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
  assert.equal(tegas.columns("abc")(1), 0);
  assert.equal(tegas.columns("a😀b")(3), 3);
  assert.equal(tegas.columns("ab")(9), 2);
});

test("a file is there only under exactly its name", async () => {
  const folders = {
    "": [["a.png", true, false], ["Two.log", true, false], ["two.log", true, false], ["sub", false, true]],
    sub: [["b.png", true, false]],
  };
  const has = tegas.finder(async (parts) => folders[parts.join("/")] ?? []);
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

test("a huge number of problems is cut, and each line is read once", async () => {
  const text = "[x]{date} ".repeat(3000) + "\n";
  const { diagnostics } = await tegas.check(core, invoice + "\n" + text, none);
  assert.ok(diagnostics.length > 3000);
  const lines = (invoice + "\n" + text).split("\n");
  let reads = 0;
  const { problems, hidden } = tegas.shown(diagnostics, lines.length, (n) => ((reads += 1), lines[n]));
  assert.equal(problems.length, 1000);
  assert.equal(hidden, diagnostics.length - 1000);
  assert.ok(reads <= new Set(problems.map((p) => p.line)).size);
});

test("a text over the limit is told apart, in bytes", () => {
  assert.equal(tegas.tooLargeToCheck("a".repeat(tegas.limits.text)), false);
  assert.equal(tegas.tooLargeToCheck("a".repeat(tegas.limits.text + 1)), true);
  assert.equal(tegas.tooLargeToCheck("é".repeat(tegas.limits.text / 2 + 1)), true);
});

const many = (n) => invoice + "\n" + Array.from({ length: n }, (_, i) => `![a picture](p${i}.png)\n`).join("\n");

test("many names beside a large folder list it once, up to the limit", async () => {
  const folder = Array.from({ length: 20000 }, (_, i) => [`p${i}.png`, true, false]);
  let listed = 0;
  const has = tegas.finder(async () => ((listed += 1), folder));
  const result = await tegas.check(core, many(600), has);
  assert.equal(listed, 1);
  assert.equal(result.found.length, tegas.limits.names);
  assert.equal(result.skipped, 600 - tegas.limits.names);
  // The names over the limit are reported, never taken as there.
  assert.equal(codes(result).filter((c) => c === "T1704").length, result.skipped);
});

test("the lookups stop when the text is no longer wanted", async () => {
  let asked = 0;
  const result = await tegas.check(core, many(20), async () => ((asked += 1), true), () => asked >= 3);
  assert.equal(result, undefined);
  assert.equal(asked, 3);
});

test("one document is never checked twice at once", async () => {
  let running = 0;
  let most = 0;
  let runs = 0;
  const check = tegas.oneAtATime(async () => {
    most = Math.max(most, (running += 1));
    await new Promise((resolve) => setImmediate(resolve));
    running -= 1;
    runs += 1;
  });
  await Promise.all([check("a"), check("a"), check("a")]);
  assert.deepEqual([most, runs], [1, 2]);
  await check("a");
  assert.equal(runs, 3);
});

test("a symbolic link is never followed", async () => {
  // As VS Code gives them: 1 file, 2 folder, 64 more for a link.
  const folders = { "": [["a.png", 65], ["out", 66], ["sub", 2]], out: [["b.png", 1]], sub: [["c.png", 65]] };
  const has = tegas.finder(async (parts) => tegas.entries(folders[parts.join("/")] ?? []));
  for (const name of ["a.png", "out/b.png", "sub/c.png"]) assert.equal(await has(name), false, name);
});

test("a picture that is too large is not read", async () => {
  const read = async () => assert.fail("read");
  const one = await tegas.attached(["a.png"], "", async () => tegas.limits.picture + 1, read);
  assert.match(one.message, /a\.png is larger than 5 MB/);
  // One picture, shown five times.
  const text = "![a](a.png)\n".repeat(5);
  const sum = await tegas.attached(["a.png"], text, async () => tegas.limits.picture, read);
  assert.match(sum.message, /larger than 20 MB together/);
  // The same picture, written with the Kelvin sign, which the core reads as K.
  const kelvin = await tegas.attached(["K.png"], "![a](\u212A.png)\n".repeat(5), async () => tegas.limits.picture, read);
  assert.match(kelvin.message, /larger than 20 MB together/);
  const small = await tegas.attached(["a.png", "a.log"], text, async () => 3, async () => new Uint8Array(3));
  assert.deepEqual([...small.files].map(([n, b]) => [n, b.length]), [["a.png", 3], ["a.log", 0]]);
});

test("a check that fails does not lose the one that waits", async () => {
  let runs = 0;
  const check = tegas.oneAtATime(async () => {
    runs += 1;
    await null;
    if (runs === 1) throw new Error("the picture is gone");
  });
  check("a");
  await check("a");
  assert.equal(runs, 2);
});
