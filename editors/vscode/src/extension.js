"use strict";

const vscode = require("vscode");
const tegas = require("./core.js");
const samples = require("../dist/samples/samples.json");

function activate(context) {
  const problems = vscode.languages.createDiagnosticCollection("tegas");
  /** The preview panel of each document. */
  const previews = new Map();
  const timers = new Map();
  let core;
  const loaded = () => (core ??= tegas.load());
  const ours = (document) => document.languageId === "tegas";

  /** The folder of a document. An untitled document has none. */
  const folderOf = (document) =>
    document.isUntitled ? undefined : vscode.Uri.joinPath(document.uri, "..");

  /** Looks for named files in the folder of a document, for one check. */
  function files(document) {
    const folder = folderOf(document);
    if (!folder) return async () => false;
    return tegas.finder(async (parts) =>
      tegas.entries(await vscode.workspace.fs.readDirectory(vscode.Uri.joinPath(folder, ...parts))),
    );
  }

  /** A problem of the extension itself, which the core does not know. */
  function note(document, line, message, severity) {
    const found = new vscode.Diagnostic(document.lineAt(line).range, message, severity);
    found.source = "tegas";
    return found;
  }

  async function once(document) {
    if (document.isClosed) return;
    const version = document.version;
    // A newer text has its own check.
    const stale = () => document.isClosed || document.version !== version;
    const text = document.getText();
    if (tegas.tooLargeToCheck(text)) {
      const message =
        `This file is larger than ${tegas.limits.text / 1_000_000} MB, so it is not checked or previewed here. ` +
        "Run `tegas check` on it.";
      problems.set(document.uri, [note(document, 0, message, vscode.DiagnosticSeverity.Warning)]);
      const panel = previews.get(document.uri.toString());
      if (panel) panel.webview.html = tegas.messagePage(message);
      return;
    }
    const result = await tegas.check(loaded(), text, files(document), stale);
    if (!result) return;
    const { problems: list, hidden } = tegas.shown(result.diagnostics, document.lineCount, (n) => document.lineAt(n).text);
    const all = list.map(({ d, line, start, end }) => {
      const found = new vscode.Diagnostic(
        new vscode.Range(line, start, line, end),
        d.message,
        d.severity === "error" ? vscode.DiagnosticSeverity.Error : vscode.DiagnosticSeverity.Warning,
      );
      found.source = "tegas";
      // The quick fix is offered where the core says the fix is safe.
      found.code = d.code;
      if (d.fix === "safe") safe.add(key(document, found));
      else safe.delete(key(document, found));
      return found;
    });
    const last = document.lineCount - 1;
    const info = vscode.DiagnosticSeverity.Information;
    if (result.skipped) {
      const message =
        `Only the first ${tegas.limits.names} named files are looked for. ` +
        `The other ${result.skipped} show as not attached. Run \`tegas check\` to check them all.`;
      all.push(note(document, last, message, info));
    }
    if (hidden) all.push(note(document, last, `${hidden} more problems are not shown. Fix the ones above first.`, info));
    problems.set(document.uri, all);
    await draw(document, text, result, stale);
  }

  const check = tegas.oneAtATime(once);

  const safe = new Set();
  const key = (document, d) => `${document.uri} ${d.code} ${d.range.start.line}:${d.range.start.character}`;

  async function draw(document, text, result, stale) {
    const panel = previews.get(document.uri.toString());
    if (!panel) return;
    if (result.errors) {
      panel.webview.html = tegas.messagePage("The preview needs a document without errors. See the Problems panel.");
      return;
    }
    const uri = (name) => vscode.Uri.joinPath(folderOf(document), name);
    const { files, message } = await tegas.attached(
      result.found,
      text,
      async (name) => (await vscode.workspace.fs.stat(uri(name))).size,
      (name) => vscode.workspace.fs.readFile(uri(name)),
    );
    // The panel may be closed by now.
    if (stale() || previews.get(document.uri.toString()) !== panel) return;
    panel.webview.html = message ? tegas.messagePage(message) : tegas.preview(loaded(), text, files);
  }

  /** Checks after a short pause in typing. */
  function later(document) {
    if (!ours(document)) return;
    clearTimeout(timers.get(document));
    timers.set(
      document,
      setTimeout(() => {
        timers.delete(document);
        check(document).catch((error) => console.error(error));
      }, 250),
    );
  }

  /** The standard form as edits, or none if the text has it. */
  function edits(document) {
    const text = document.getText();
    const out = tegas.format(loaded(), text);
    if (out === text) return [];
    const all = new vscode.Range(0, 0, document.lineCount, 0);
    const changes = [vscode.TextEdit.replace(document.validateRange(all), out)];
    // VS Code keeps the line endings of the document unless it is told.
    if (document.eol === vscode.EndOfLine.CRLF) changes.push(vscode.TextEdit.setEndOfLine(vscode.EndOfLine.LF));
    return changes;
  }

  async function openPreview() {
    const document = vscode.window.activeTextEditor?.document;
    if (!document || !ours(document)) return;
    const id = document.uri.toString();
    let panel = previews.get(id);
    if (!panel) {
      panel = vscode.window.createWebviewPanel(
        "tegas.preview",
        `Preview: ${document.uri.path.split("/").pop()}`,
        { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
        // No scripts run, and the page can load no file.
        { enableScripts: false, localResourceRoots: [] },
      );
      previews.set(id, panel);
      panel.onDidDispose(() => previews.delete(id));
    } else {
      panel.reveal(undefined, true);
    }
    await check(document);
  }

  async function newFromSample() {
    const chosen = await vscode.window.showQuickPick(
      samples.map((s) => ({
        label: s.file.replace(/\.tegas$/, ""),
        description: `${s.profile.split("@")[0]}, ${s.language}`,
        detail: s.attachments && `Names files that you must add: ${s.attachments.join(", ")}`,
        file: s.file,
      })),
      { placeHolder: "Choose a sample. All names and numbers in them are made up." },
    );
    if (!chosen) return;
    const uri = vscode.Uri.joinPath(context.extensionUri, "dist", "samples", chosen.file);
    const content = new TextDecoder().decode(await vscode.workspace.fs.readFile(uri));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument({ language: "tegas", content }));
  }

  context.subscriptions.push(
    problems,
    vscode.workspace.onDidOpenTextDocument(later),
    vscode.workspace.onDidChangeTextDocument((event) => later(event.document)),
    vscode.workspace.onDidSaveTextDocument(later),
    vscode.workspace.onDidCloseTextDocument((document) => {
      clearTimeout(timers.get(document));
      timers.delete(document);
      problems.delete(document.uri);
    }),
    // An attached file may have been added or taken away in another place.
    vscode.window.onDidChangeActiveTextEditor((editor) => editor && later(editor.document)),
    vscode.window.onDidChangeWindowState((state) => {
      if (state.focused) vscode.workspace.textDocuments.forEach(later);
    }),
    vscode.languages.registerDocumentFormattingEditProvider("tegas", {
      provideDocumentFormattingEdits(document) {
        try {
          return edits(document);
        } catch (error) {
          vscode.window.showWarningMessage(`Tegas: ${tegas.why(error)}`);
          return [];
        }
      },
    }),
    vscode.languages.registerCodeActionsProvider(
      "tegas",
      {
        provideCodeActions(document, _range, { diagnostics }) {
          const fixable = diagnostics.filter((d) => d.source === "tegas" && safe.has(key(document, d)));
          if (!fixable.length) return [];
          let changes;
          try {
            changes = edits(document);
          } catch {
            // The safe fixes cannot run while a line has a syntax error.
            return [];
          }
          if (!changes.length) return [];
          const action = new vscode.CodeAction("Make all safe fixes (Tegas)", vscode.CodeActionKind.QuickFix);
          action.diagnostics = fixable;
          action.edit = new vscode.WorkspaceEdit();
          action.edit.set(document.uri, changes);
          return [action];
        },
      },
      { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] },
    ),
    vscode.commands.registerCommand("tegas.openPreview", openPreview),
    vscode.commands.registerCommand("tegas.newFromSample", newFromSample),
    { dispose: () => timers.forEach(clearTimeout) },
  );
  vscode.workspace.textDocuments.forEach(later);

  // For the tests.
  return { previewOf: (uri) => previews.get(uri.toString())?.webview.html };
}

module.exports = { activate };
