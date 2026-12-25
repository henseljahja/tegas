// The WebAssembly files are served gzip-compressed, so that each stays under the
// file size limit of common hosts. This gives the WebAssembly back. It is plain
// JavaScript because the pages of the web site use it without a build step.

/**
 * @param {string} address of a `.wasm.gzip` file
 * @param {string} tooOld what to say in a browser that cannot unpack
 * @returns {Promise<Response>}
 */
export async function unpack(address, tooOld) {
  if (typeof DecompressionStream !== "function") throw new Error(tooOld);
  const answer = await fetch(address);
  if (!answer.ok) throw new Error(`${address}: HTTP ${answer.status}`);
  const file = await answer.blob();
  // A host that sends `Content-Encoding: gzip` makes the browser unpack the file
  // first, and unpacking it again would fail with no useful words.
  const [first, second] = new Uint8Array(await file.slice(0, 2).arrayBuffer());
  if (first !== 0x1f || second !== 0x8b) {
    throw new Error(`${address}: the host serves this file wrongly. It must send the .wasm.gzip file as it is, without "Content-Encoding: gzip".`);
  }
  return new Response(file.stream().pipeThrough(new DecompressionStream("gzip")), {
    headers: { "Content-Type": "application/wasm" },
  });
}
