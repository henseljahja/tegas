import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { loginAnswer } from "../../src/answer.ts";
import { codeId, codeOf, sourceId, vouchedId } from "../../src/codes.ts";
import { en, id, translate } from "../../src/i18n.ts";
import { inAppBrowser } from "../../src/inapp.ts";
import { parsePerson } from "../../src/people.ts";
import { unpack } from "../../src/unpack.js";

test("both languages have every text, with the same placeholders", () => {
  assert.deepEqual(Object.keys(id), Object.keys(en));
  const marks = (text: string) => (text.match(/\{\w+\}/g) ?? []).sort();
  for (const key of Object.keys(en) as (keyof typeof en)[]) {
    assert.ok(id[key].length > 0, key);
    assert.deepEqual(marks(id[key]), marks(en[key]), key);
  }
  assert.equal(translate("id", "countSigned", { signed: 2, required: 5 }), "2 dari 5 sudah tanda tangan");
});

test("in-app browsers are noticed and Safari and Chrome are not", () => {
  const iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)";
  const android = "Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko)";
  assert.ok(inAppBrowser(`${iphone} Mobile/15E148 Instagram 350.0`));
  assert.ok(inAppBrowser(`${iphone} Mobile/15E148`));
  assert.ok(inAppBrowser("Mozilla/5.0 (Linux; Android 15; Pixel 8; wv) AppleWebKit/537.36 Chrome/140 Mobile Safari/537.36"));
  assert.ok(inAppBrowser(`${android} Chrome/140 Mobile Safari/537.36 [FB_IAB/FB4A;FBAV/470.0]`));
  assert.ok(!inAppBrowser(`${iphone} Version/18.0 Mobile/15E148 Safari/604.1`));
  assert.ok(!inAppBrowser(`${iphone} CriOS/140.0 Mobile/15E148 Safari/604.1`));
  assert.ok(!inAppBrowser(`${android} Chrome/140 Mobile Safari/537.36`));
});

test("the login answer is read from the query or from the fragment", () => {
  assert.deepEqual(loginAnswer("?state=a&code=b", ""), { state: "a", code: "b", idToken: null, error: null });
  assert.equal(loginAnswer("", "#id_token=x.y.z&state=a")?.idToken, "x.y.z");
  assert.equal(loginAnswer("?state=a&error=access_denied<script>", "")?.error, "access_deniedscript");
  assert.equal(loginAnswer("?code=b", "#section"), null);
});

test("a person is a name and an email", () => {
  assert.deepEqual(parsePerson(" Budi Santoso <budi@client.example> "), {
    name: "Budi Santoso",
    email: "budi@client.example",
  });
  assert.equal(parsePerson("Budi <Budi@Client.EXAMPLE>")?.email, "Budi@client.example");
  assert.equal(parsePerson("budi@client.example"), null);
  assert.equal(parsePerson("<budi@client.example>"), null);
});

test("the release hashes cover every file but the host's settings", () => {
  const folder = mkdtempSync(join(tmpdir(), "tegas-hash-"));
  try {
    mkdirSync(join(folder, "assets"));
    writeFileSync(join(folder, "assets", "a.js"), "abc");
    writeFileSync(join(folder, "tegas-settings.json"), "{}");
    const out = execFileSync(process.execPath, [join(import.meta.dirname, "../../scripts/hash-release.mjs"), folder], {
      encoding: "utf8",
    });
    assert.equal(out, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  assets/a.js\n");
  } finally {
    rmSync(folder, { recursive: true });
  }
});

test("every code of the sealed file rules has an Indonesian text", () => {
  const rules = readFileSync(join(import.meta.dirname, "../../../crates/tegas-seal/src/error.rs"), "utf8");
  const codes = [...rules.matchAll(/^ {4}(S\d{4}) "/gm)].map((m) => m[1]!);
  assert.ok(codes.length > 70, String(codes.length));
  assert.deepEqual(Object.keys(codeId).sort(), codes.sort());
});

test("the code is read from the start of an engine message only", () => {
  assert.equal(codeOf("S4005 signature-wrong: wrong"), "S4005");
  assert.equal(codeOf("2: S5007 key-unknown: x"), "S5007");
  assert.equal(codeOf("The file named S4005.png is missing"), undefined);
  assert.equal(codeOf("The sealed file has no such file."), undefined);
});

test("who vouches is translated, and unknown words stay as they are", () => {
  assert.equal(vouchedId("Google, managed by client.example"), "Google, dikelola oleh client.example");
  assert.equal(vouchedId("something new"), "something new");
  assert.equal(sourceId("company file from https://a.example/x"), "berkas perusahaan dari https://a.example/x");
  assert.equal(
    sourceId("imported company file of a.example, fingerprint ab12"),
    "berkas perusahaan a.example yang diimpor, sidik jari ab12",
  );
  assert.equal(sourceId("built-in"), "bawaan");
});

test("each example file that a template needs is there", () => {
  const root = join(import.meta.dirname, "../../..");
  const samples = JSON.parse(readFileSync(join(root, "conformance/samples/samples.json"), "utf8")) as {
    file: string;
    attachments?: string[];
  }[];
  for (const name of samples.flatMap((s) => s.attachments ?? [])) {
    assert.ok(readFileSync(join(root, "web/src/examples", name)).length > 0, name);
  }
});

test("a browser that cannot unpack is told so", async (t) => {
  const stream = globalThis.DecompressionStream;
  t.after(() => (globalThis.DecompressionStream = stream));
  Reflect.deleteProperty(globalThis, "DecompressionStream");
  await assert.rejects(unpack("core_bg.wasm.gzip", "Use a newer browser."), /^Error: Use a newer browser\.$/);
});
