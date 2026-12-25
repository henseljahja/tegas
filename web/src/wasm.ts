/** Loads the WebAssembly modules. `engine` holds everything `core` holds, plus
 * the PDF engine, and is large. */
import { t } from "./ui.ts";
import { unpack } from "./unpack.js";
import type * as Core from "./wasm/core/core.js";
import coreWasm from "./wasm/core/core_bg.wasm.gzip?url";
import engineWasm from "./wasm/engine/engine_bg.wasm.gzip?url";

export type Tegas = typeof Core;

let small: Promise<Tegas> | undefined;
let large: Promise<Tegas> | undefined;

async function load(module: Promise<Tegas>, wasm: string): Promise<Tegas> {
  const loaded = await module;
  await loaded.default({ module_or_path: await unpack(wasm, t("unpackOld")) });
  return loaded;
}

export function core(): Promise<Tegas> {
  // A failed load is tried again the next time.
  return (small ??= load(import("./wasm/core/core.js"), coreWasm).catch((error) => {
    small = undefined;
    throw error;
  }));
}

export function engine(): Promise<Tegas> {
  return (large ??= load(import("./wasm/engine/engine.js") as Promise<Tegas>, engineWasm).catch((error) => {
    large = undefined;
    throw error;
  }));
}
