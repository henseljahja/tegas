/** Loads the WebAssembly modules. `engine` holds everything `core` holds, plus
 * the PDF engine, and is large. */
import type * as Core from "./wasm/core/core.js";

export type Tegas = typeof Core;

let small: Promise<Tegas> | undefined;
let large: Promise<Tegas> | undefined;

async function load(module: Promise<Tegas>): Promise<Tegas> {
  const loaded = await module;
  await loaded.default();
  return loaded;
}

export function core(): Promise<Tegas> {
  // A failed load is tried again the next time.
  return (small ??= load(import("./wasm/core/core.js")).catch((error) => {
    small = undefined;
    throw error;
  }));
}

export function engine(): Promise<Tegas> {
  return (large ??= load(import("./wasm/engine/engine.js") as Promise<Tegas>).catch((error) => {
    large = undefined;
    throw error;
  }));
}
