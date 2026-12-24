// Builds the add-on with cargo and puts it beside index.js as tegas.node.
"use strict";
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

execFileSync("cargo", ["build", "--release", "-j4", "--manifest-path", path.join(__dirname, "Cargo.toml")], {
  stdio: "inherit",
});
const target = process.env.CARGO_TARGET_DIR
  ? path.resolve(process.env.CARGO_TARGET_DIR)
  : path.join(__dirname, "target");
const name = {
  darwin: "libtegas_node.dylib",
  linux: "libtegas_node.so",
  win32: "tegas_node.dll",
}[process.platform];
if (!name) throw new Error(`no library name is known for ${process.platform}`);
fs.copyFileSync(path.join(target, "release", name), path.join(__dirname, "tegas.node"));
