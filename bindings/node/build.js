// Builds the WebAssembly module into wasm/, with cargo and wasm-bindgen.
"use strict";
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const VERSION = "0.2.130"; // the same as `wasm-bindgen` in Cargo.toml
const root = path.resolve(__dirname, "../..");
const run = (command, args, env) =>
  execFileSync(command, args, { stdio: "inherit", env: { ...process.env, ...env } });

let bindgen = process.env.WASM_BINDGEN;
if (!bindgen) {
  const tools = path.join(__dirname, ".tools");
  bindgen = path.join(tools, "bin", process.platform === "win32" ? "wasm-bindgen.exe" : "wasm-bindgen");
  if (!fs.existsSync(bindgen)) {
    run("cargo", ["install", "wasm-bindgen-cli", "--version", VERSION, "--locked", "--root", tools]);
  }
}
const target = path.resolve(process.env.CARGO_TARGET_DIR || path.join(__dirname, "target"));
const home = process.env.CARGO_HOME || path.join(require("node:os").homedir(), ".cargo");
// The stack of a native program, not the 1 MiB of WebAssembly. The released
// file must not hold the folders of the computer that built it.
const flags = [
  "-Clink-arg=-zstack-size=8388608",
  `--remap-path-prefix=${root}=tegas`,
  `--remap-path-prefix=${home}=cargo`,
];
run(
  "cargo",
  ["build", "--locked", "--release", "--target", "wasm32-unknown-unknown", "--manifest-path", path.join(__dirname, "Cargo.toml")],
  { CARGO_ENCODED_RUSTFLAGS: flags.join("\x1f") },
);
const out = path.join(__dirname, "wasm");
fs.rmSync(out, { recursive: true, force: true });
run(bindgen, [
  "--target", "nodejs", "--no-typescript", "--out-dir", out, "--out-name", "tegas",
  path.join(target, "wasm32-unknown-unknown/release/tegas_node.wasm"),
]);
fs.copyFileSync(path.join(root, "LICENSE"), path.join(__dirname, "LICENSE"));
run(process.platform === "win32" ? "python" : "python3", [
  path.join(root, "scripts/third-party-notices.py"), path.join(__dirname, "THIRD-PARTY-NOTICES.txt"),
]);
