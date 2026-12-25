import assert from "node:assert/strict";
import { test } from "node:test";
import { gzipSync } from "node:zlib";

import { unpack } from "../../src/unpack.js";

const WASM = Uint8Array.from([0, 97, 115, 109, 1, 0, 0, 0]);

function host(t, body, status = 200) {
  t.mock.method(globalThis, "fetch", async () => new Response(body, { status }));
}

test("a gzip file of the host gives the WebAssembly back", async (t) => {
  host(t, gzipSync(WASM));
  const answer = await unpack("core_bg.wasm.gzip", "old");
  assert.equal(answer.headers.get("content-type"), "application/wasm");
  assert.deepEqual(new Uint8Array(await answer.arrayBuffer()), WASM);
});

test("a file that arrives unpacked names the host as the cause", async (t) => {
  host(t, WASM);
  await assert.rejects(unpack("core_bg.wasm.gzip", "old"), /core_bg\.wasm\.gzip: the host serves this file wrongly.*Content-Encoding: gzip/);
});

test("an HTTP error is named with its status", async (t) => {
  host(t, "gone", 404);
  await assert.rejects(unpack("core_bg.wasm.gzip", "old"), /core_bg\.wasm\.gzip: HTTP 404/);
});
