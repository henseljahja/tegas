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
  if (!answer.ok || !answer.body) throw new Error(`${address}: HTTP ${answer.status}`);
  return new Response(answer.body.pipeThrough(new DecompressionStream("gzip")), {
    headers: { "Content-Type": "application/wasm" },
  });
}
