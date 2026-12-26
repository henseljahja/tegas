/** Runs the tests of suite.js in a VS Code of its own: its own settings,
 * extensions and workspace, all in a temporary folder. */
"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { downloadAndUnzipVSCode, runTests } = require("@vscode/test-electron");

const version = "1.151.1";

async function main() {
  const root = path.resolve(__dirname, "../..");
  // A short path: VS Code opens a socket below it.
  const temporary = fs.mkdtempSync(path.join(process.env.TEGAS_TEST_DIR ?? os.tmpdir(), "vt-"));
  const workspace = path.join(temporary, "w");
  fs.mkdirSync(workspace);
  // Set in the terminal of VS Code, and it would start VS Code as Node.
  delete process.env.ELECTRON_RUN_AS_NODE;
  try {
    await runTests({
      vscodeExecutablePath: await downloadAndUnzipVSCode({
        version,
        cachePath: process.env.TEGAS_VSCODE_CACHE ?? path.join(root, ".vscode-test"),
      }),
      extensionDevelopmentPath: root,
      extensionTestsPath: path.join(__dirname, "suite.js"),
      extensionTestsEnv: { TEGAS_ROOT: root },
      launchArgs: [
        workspace,
        `--user-data-dir=${path.join(temporary, "u")}`,
        `--extensions-dir=${path.join(temporary, "e")}`,
        "--disable-extensions",
        "--disable-telemetry",
        "--disable-updates",
        "--disable-workspace-trust",
      ],
    });
  } finally {
    fs.rmSync(temporary, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
