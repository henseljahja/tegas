/** Builds the command once, for the tests that exchange files with the page. */
import { execFileSync } from "node:child_process";
import { join } from "node:path";

export const root = join(import.meta.dirname, "../../..");
export const target = process.env.CARGO_TARGET_DIR ?? join(root, "target/wasm");
export const tegas = join(target, "debug/tegas");

export default function setup(): void {
  execFileSync("cargo", ["build", "-q", "-j4", "-p", "tegas-cli"], {
    cwd: root,
    env: { ...process.env, CARGO_TARGET_DIR: target },
    stdio: "inherit",
  });
}
