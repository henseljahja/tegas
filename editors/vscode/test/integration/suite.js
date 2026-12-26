"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");

const root = process.env.TEGAS_ROOT;

async function until(what, done) {
  for (let n = 0; n < 200; n += 1) {
    if (done()) return;
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  throw new Error(`Waited too long: ${what}`);
}

const problems = (uri) => vscode.languages.getDiagnostics(uri).map((d) => d.code);
const shows = (uri, wanted) =>
  until(`${wanted.join() || "no problems"}, has ${problems(uri)}`, () => String(problems(uri)) === String(wanted));

/** Copies a sample into the workspace, opens it and waits for its first check. */
async function open(file) {
  const folder = vscode.workspace.workspaceFolders[0].uri;
  const uri = vscode.Uri.joinPath(folder, file);
  fs.copyFileSync(path.join(root, "dist/samples", file), uri.fsPath);
  let checked = false;
  const listener = vscode.languages.onDidChangeDiagnostics((e) => {
    checked ||= e.uris.some((u) => u.toString() === uri.toString());
  });
  const document = await vscode.workspace.openTextDocument(uri);
  await vscode.window.showTextDocument(document, vscode.ViewColumn.One);
  await until(`the first check of ${file}`, () => checked);
  listener.dispose();
  return document;
}

async function change(document, from, to) {
  const text = document.getText();
  const at = text.lastIndexOf(from);
  assert.ok(at >= 0, from);
  const edit = new vscode.WorkspaceEdit();
  edit.replace(document.uri, new vscode.Range(document.positionAt(at), document.positionAt(at + from.length)), to);
  assert.ok(await vscode.workspace.applyEdit(edit));
}

exports.run = async function run() {
  const extension = vscode.extensions.getExtension("straventa.tegas");
  const api = await extension.activate();

  // A sample has no problems.
  const document = await open("invoice-network-en.tegas");
  const { uri } = document;
  const original = document.getText();
  assert.equal(document.languageId, "tegas");
  await shows(uri, []);

  // A broken total.
  await change(document, "USD -250", "USD -251");
  await shows(uri, ["T1602"]);
  await change(document, "USD -251", "USD -250");
  await shows(uri, []);

  // Format Document.
  await change(document, "## Payment {#payment}", "## Payment {#payment}  ");
  await shows(uri, ["T1006"]);
  const edits = await vscode.commands.executeCommand("vscode.executeFormatDocumentProvider", uri, {});
  const formatted = new vscode.WorkspaceEdit();
  formatted.set(uri, edits);
  assert.ok(await vscode.workspace.applyEdit(formatted));
  assert.equal(document.getText(), original);
  await shows(uri, []);

  // The quick fix.
  await change(document, "## Payment {#payment}", "## Payment {#payment}  ");
  await shows(uri, ["T1006"]);
  const [problem] = vscode.languages.getDiagnostics(uri);
  const actions = await vscode.commands.executeCommand(
    "vscode.executeCodeActionProvider",
    uri,
    problem.range,
    vscode.CodeActionKind.QuickFix.value,
  );
  const fix = actions.find((a) => a.title === "Make all safe fixes (Tegas)");
  assert.ok(fix, "no quick fix");
  assert.ok(await vscode.workspace.applyEdit(fix.edit));
  assert.equal(document.getText(), original);
  await shows(uri, []);

  // The preview.
  await vscode.commands.executeCommand("tegas.openPreview");
  await until("the preview", () => api.previewOf(uri)?.includes("Commercial invoice"));
  assert.match(api.previewOf(uri), /default-src 'none'/);
  await until("the tab of the preview", () =>
    vscode.window.tabGroups.all.some((g) => g.tabs.some((t) => t.label === "Preview: invoice-network-en.tegas")),
  );
  await change(document, "USD -250", "USD -251");
  await until("the preview of a wrong text", () => api.previewOf(uri).includes("without errors"));

  // Attached files are looked up in the folder of the document.
  const folder = vscode.workspace.workspaceFolders[0].uri.fsPath;
  const picture = path.join(folder, "new-invoice.png");
  fs.copyFileSync(path.join(root, "../../web/src/examples/new-invoice.png"), picture);
  const guide = await open("user-guide-invoice-en.tegas");
  await shows(guide.uri, []);
  fs.rmSync(picture);
  // It is looked at again when the editor comes back to it.
  await vscode.window.showTextDocument(document, vscode.ViewColumn.One);
  await vscode.window.showTextDocument(guide, vscode.ViewColumn.One);
  await until("T1704", () => problems(guide.uri).includes("T1704"));
};
