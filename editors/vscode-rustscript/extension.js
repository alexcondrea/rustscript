"use strict";

const vscode = require("vscode");
const { execFile, spawn } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");

const DEBOUNCE_MS = 150;

/** @type {vscode.DiagnosticCollection} */
let diagnosticCollection;
/** @type {vscode.StatusBarItem} */
let statusBarItem;
/** @type {vscode.OutputChannel} */
let outputChannel;

/** @type {Map<string, NodeJS.Timeout>} */
const pendingTimers = new Map();
/** @type {Map<string, number>} */
const checkGenerations = new Map();
/** @type {Map<string, any[]>} */
const documentSymbols = new Map();

/**
 * Checks whether a document is a RustScript (.rsx) document.
 * @param {vscode.TextDocument | undefined} doc
 * @returns {boolean}
 */
function isRustScriptDocument(doc) {
  if (!doc) return false;
  return doc.languageId === "rustscript" || doc.fileName.endsWith(".rsx");
}

/**
 * Finds the workspace folder containing `uri`, or the first open workspace folder.
 * @param {vscode.Uri | undefined} uri
 * @returns {string | undefined}
 */
function getWorkspaceRoot(uri) {
  if (uri) {
    const folder = vscode.workspace.getWorkspaceFolder(uri);
    if (folder) return folder.uri.fsPath;
  }
  const first = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
  return first ? first.uri.fsPath : undefined;
}

/**
 * Resolves the `rsc` executable path:
 * 1. `rustscript.rscPath` setting
 * 2. `<workspace>/target/release/rsc`
 * 3. `<workspace>/target/debug/rsc`
 * 4. `rsc` on `PATH`
 * @param {vscode.Uri | undefined} uri
 * @returns {string}
 */
function resolveRscPath(uri) {
  const config = vscode.workspace.getConfiguration("rustscript", uri);
  const configured = (config.get("rscPath") || "").trim();
  const workspaceRoot = getWorkspaceRoot(uri);

  if (configured) {
    if (workspaceRoot && configured.includes("${workspaceFolder}")) {
      return configured.replace(/\$\{workspaceFolder\}/g, workspaceRoot);
    }
    if (workspaceRoot && !path.isAbsolute(configured) && configured.includes(path.sep)) {
      return path.resolve(workspaceRoot, configured);
    }
    return configured;
  }

  const exeName = process.platform === "win32" ? "rsc.exe" : "rsc";
  if (workspaceRoot) {
    const releaseBin = path.join(workspaceRoot, "target", "release", exeName);
    if (fs.existsSync(releaseBin)) return releaseBin;

    const debugBin = path.join(workspaceRoot, "target", "debug", exeName);
    if (fs.existsSync(debugBin)) return debugBin;
  }

  return "rsc";
}

/** @type {WeakMap<vscode.Diagnostic, any>} */
const diagnosticFixes = new WeakMap();

/**
 * Converts an `rsc check --json` diagnostic entry into a `vscode.Diagnostic`.
 * @param {any} d
 * @returns {vscode.Diagnostic}
 */
function toVscodeDiagnostic(d) {
  const startLine = Math.max(0, (Number(d.start_line) || 1) - 1);
  const startCol = Math.max(0, (Number(d.start_col) || 1) - 1);
  const endLine = Math.max(startLine, (Number(d.end_line || d.start_line) || 1) - 1);
  let endCol = Math.max(0, (Number(d.end_col || d.start_col) || 1) - 1);

  if (endLine === startLine && endCol <= startCol) {
    endCol = startCol + 1;
  }

  const range = new vscode.Range(startLine, startCol, endLine, endCol);

  let message = d.message || "RustScript error";
  if (d.expected != null && d.found != null) {
    message += `\nexpected \`${d.expected}\`, found \`${d.found}\``;
  } else if (d.expected != null) {
    message += `\nexpected \`${d.expected}\``;
  } else if (d.found != null) {
    message += `\nfound \`${d.found}\``;
  }
  if (d.help) {
    message += `\nhelp: ${d.help}`;
  }

  let severity = vscode.DiagnosticSeverity.Error;
  if (d.severity === "warning") {
    severity = vscode.DiagnosticSeverity.Warning;
  } else if (d.severity === "info") {
    severity = vscode.DiagnosticSeverity.Information;
  } else if (d.severity === "hint") {
    severity = vscode.DiagnosticSeverity.Hint;
  }

  const diag = new vscode.Diagnostic(range, message, severity);
  diag.source = `rsc (${d.phase || "check"})`;
  if (d.fix && typeof d.fix === "object") {
    diagnosticFixes.set(diag, d.fix);
  }
  return diag;
}

/**
 * Formats elapsed milliseconds concisely for the status bar.
 * @param {number} elapsedMs
 * @returns {string}
 */
function formatElapsedMs(elapsedMs) {
  if (typeof elapsedMs !== "number" || Number.isNaN(elapsedMs)) return "";
  if (elapsedMs < 1) return `${elapsedMs.toFixed(1)}ms`;
  return `${Math.round(elapsedMs)}ms`;
}

/**
 * Updates the status bar item for the active document.
 * @param {vscode.TextDocument | undefined} doc
 * @param {{ ok: boolean, elapsed_ms?: number, diagnostics?: any[], missingBinary?: boolean } | null} result
 */
function updateStatusBar(doc, result) {
  const activeDoc = vscode.window.activeTextEditor && vscode.window.activeTextEditor.document;
  if (!isRustScriptDocument(activeDoc)) {
    statusBarItem.hide();
    return;
  }

  if (doc && activeDoc && doc.uri.toString() !== activeDoc.uri.toString()) {
    return;
  }

  if (!result) {
    statusBarItem.text = "$(sync~spin) rsc";
    statusBarItem.tooltip = "RustScript: checking...";
    statusBarItem.show();
    return;
  }

  if (result.missingBinary) {
    statusBarItem.text = "$(warning) rsc not found";
    statusBarItem.tooltip = "Could not locate `rsc`. Configure `rustscript.rscPath` or build `target/release/rsc`.";
    statusBarItem.show();
    return;
  }

  const diags = Array.isArray(result.diagnostics) ? result.diagnostics : [];
  const errorCount = diags.filter((d) => !d.severity || d.severity === "error").length;
  const warningCount = diags.filter((d) => d.severity === "warning").length;
  const plural = (count, word) => (count === 1 ? `1 ${word}` : `${count} ${word}s`);
  if (result.ok && errorCount === 0) {
    const timing = formatElapsedMs(result.elapsed_ms);
    const icon = warningCount > 0 ? "$(warning)" : "$(check)";
    const warnings = warningCount > 0 ? ` (${plural(warningCount, "warning")})` : "";
    statusBarItem.text = `${icon} rsc${timing ? ` ${timing}` : ""}${warnings}`;
    statusBarItem.tooltip = `RustScript typecheck passed${timing ? ` in ${result.elapsed_ms}ms` : ""}${
      warningCount > 0 ? ` with ${plural(warningCount, "warning")}` : ""
    }`;
  } else {
    // A failed check without any diagnostic still shows as one error.
    const label = plural(Math.max(errorCount, 1), "error");
    const warnings = warningCount > 0 ? `, ${plural(warningCount, "warning")}` : "";
    statusBarItem.text = `$(error) rsc (${label}${warnings})`;
    statusBarItem.tooltip = `RustScript typecheck found ${label}${warnings}. Click to re-check.`;
  }
  statusBarItem.show();
}

/**
 * Executes `rsc check --json <targetPath>` and returns parsed JSON output.
 * @param {string} rscBin
 * @param {string} targetPath
 * @param {string} cwd
 * @returns {Promise<{ ok: boolean, elapsed_ms?: number, diagnostics: any[], missingBinary?: boolean }>}
 */
function execRscCheck(rscBin, targetPath, cwd) {
  return new Promise((resolve) => {
    execFile(rscBin, ["check", "--json", targetPath], { cwd, maxBuffer: 4 * 1024 * 1024 }, (err, stdout, stderr) => {
      const raw = (stdout || "").trim();
      if (raw) {
        try {
          const parsed = JSON.parse(raw);
          resolve({
            ok: Boolean(parsed.ok),
            elapsed_ms: parsed.elapsed_ms,
            diagnostics: Array.isArray(parsed.diagnostics) ? parsed.diagnostics : []
          });
          return;
        } catch (_) {
          // Fall through to error handling below
        }
      }

      if (err && err.code === "ENOENT") {
        resolve({ ok: false, diagnostics: [], missingBinary: true });
        return;
      }

      const fallbackMessage = (stderr || (err && err.message) || "Failed to execute rsc check").trim();
      resolve({
        ok: false,
        diagnostics: [
          {
            severity: "error",
            phase: "cli",
            message: fallbackMessage,
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 1
          }
        ]
      });
    });
  });
}

/**
 * Runs `rsc check --json` for a document (using a temp file when `doc.isDirty`).
 * @param {vscode.TextDocument} doc
 * @returns {Promise<{ ok: boolean, elapsed_ms?: number, diagnostics: any[], missingBinary?: boolean } | null>}
 */
async function checkDocument(doc) {
  if (!isRustScriptDocument(doc)) return null;

  const key = doc.uri.toString();
  const generation = (checkGenerations.get(key) || 0) + 1;
  checkGenerations.set(key, generation);

  const rscBin = resolveRscPath(doc.uri);
  const cwd = getWorkspaceRoot(doc.uri) || path.dirname(doc.uri.fsPath);

  let targetPath = doc.uri.fsPath;
  let tmpFilePath = null;

  if (doc.isDirty || doc.uri.scheme !== "file") {
    const suffix = `${process.pid}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}.rsx`;
    tmpFilePath = path.join(os.tmpdir(), `rsc-check-${suffix}`);
    try {
      await fs.promises.writeFile(tmpFilePath, doc.getText(), "utf8");
      targetPath = tmpFilePath;
    } catch (writeErr) {
      outputChannel.appendLine(`[rsc] Failed to write temp file: ${writeErr.message}`);
      return null;
    }
  }

  let result;
  try {
    result = await execRscCheck(rscBin, targetPath, cwd);
  } finally {
    if (tmpFilePath) {
      fs.promises.unlink(tmpFilePath).catch(() => {});
    }
  }

  // Discard stale results if a newer edit triggered another check
  if (checkGenerations.get(key) !== generation) {
    return null;
  }

  if (result.missingBinary) {
    diagnosticCollection.delete(doc.uri);
    updateStatusBar(doc, result);
    return result;
  }

  const vscodeDiags = result.diagnostics.map(toVscodeDiagnostic);
  diagnosticCollection.set(doc.uri, vscodeDiags);
  updateStatusBar(doc, result);
  if (doc.uri.scheme === "file") {
    refreshSymbols(doc).catch(() => {});
  }
  return result;
}

/**
 * Queries `rsc symbols --json <file>` and caches project symbols for Hover / Go-to-Def / Completions.
 * @param {vscode.TextDocument} doc
 */
function refreshSymbols(doc) {
  return new Promise((resolve) => {
    const rscBin = resolveRscPath(doc.uri);
    const cwd = getWorkspaceRoot(doc.uri) || path.dirname(doc.uri.fsPath);
    execFile(rscBin, ["symbols", "--json", doc.uri.fsPath], { cwd, maxBuffer: 4 * 1024 * 1024 }, (err, stdout) => {
      if (!err && stdout) {
        try {
          const parsed = JSON.parse(stdout.trim());
          if (parsed && Array.isArray(parsed.symbols)) {
            documentSymbols.set(doc.uri.toString(), parsed.symbols);
          }
        } catch (_) {}
      }
      resolve();
    });
  });
}

/**
 * Formats a document's text via `rsc fmt --stdin`.
 * @param {vscode.TextDocument} doc
 * @returns {Promise<string | null>}
 */
function formatWithRsc(doc) {
  return new Promise((resolve) => {
    const rscBin = resolveRscPath(doc.uri);
    const cwd = getWorkspaceRoot(doc.uri) || (doc.uri.scheme === "file" ? path.dirname(doc.uri.fsPath) : undefined);
    const child = spawn(rscBin, ["fmt", "--stdin"], { cwd });
    let stdout = "";
    child.stdout.on("data", (chunk) => {
      stdout += chunk.toString("utf8");
    });
    child.on("error", () => resolve(null));
    child.on("close", (code) => {
      if (code === 0 && stdout) {
        resolve(stdout);
      } else {
        resolve(null);
      }
    });
    child.stdin.write(doc.getText(), "utf8");
    child.stdin.end();
  });
}

function findSymbolOrMethod(doc, position) {
  const range = doc.getWordRangeAtPosition(position);
  if (!range) return null;
  const word = doc.getText(range);
  const linePrefix = doc.lineAt(position.line).text.slice(0, range.start.character).trimEnd();
  const isMember = linePrefix.endsWith(".") || linePrefix.endsWith("?.");
  const syms = documentSymbols.get(doc.uri.toString()) || [];

  if (isMember) {
    for (const s of syms) {
      for (const m of s.methods || []) {
        if (m.name === word) return m;
      }
    }
  }

  for (const s of syms) {
    if (s.name === word) return s;
  }
  for (const s of syms) {
    for (const m of s.methods || []) {
      if (m.name === word) return m;
    }
  }
  return null;
}

class RustScriptFormattingProvider {
  async provideDocumentFormattingEdits(document) {
    const formatted = await formatWithRsc(document);
    if (!formatted || formatted === document.getText()) return [];
    const lastLine = document.lineCount - 1;
    const fullRange = new vscode.Range(0, 0, lastLine, document.lineAt(lastLine).text.length);
    return [vscode.TextEdit.replace(fullRange, formatted)];
  }
}

class RustScriptHoverProvider {
  provideHover(document, position) {
    const match = findSymbolOrMethod(document, position);
    if (!match || !match.signature) return null;
    const md = new vscode.MarkdownString();
    md.appendCodeblock(match.signature, "rustscript");
    return new vscode.Hover(md);
  }
}

class RustScriptDefinitionProvider {
  provideDefinition(document, position) {
    const match = findSymbolOrMethod(document, position);
    if (!match || !match.file) return null;
    const pos = new vscode.Position(Math.max(0, (match.line || 1) - 1), Math.max(0, (match.col || 1) - 1));
    return new vscode.Location(vscode.Uri.file(match.file), pos);
  }
}

// Methods of the base language, and those a standard module adds to a type
// in the files that import it.
const BASE_METHODS = ["abs", "len", "push", "pop", "remove", "to_utf8", "render"];
const STD_MODULE_METHODS = {
  "std/list": ["all", "any", "contains", "find", "fold", "group_by", "is_empty", "join", "sort_by", "sort_by_key", "sum"],
  "std/map": ["contains_key", "is_empty", "keys", "values"],
  "std/text": ["chars", "contains", "ends_with", "is_empty", "replace", "split", "starts_with", "to_lower", "to_upper", "trim"]
};

/** @param {string} text */
function availableMethods(text) {
  const methods = [...BASE_METHODS];
  for (const [module, names] of Object.entries(STD_MODULE_METHODS)) {
    const imported = new RegExp(`^use ${module.replace("/", "\\/")}(::|\\s|$)`, "m").test(text);
    if (imported) methods.push(...names);
  }
  return methods;
}

class RustScriptCompletionProvider {
  provideCompletionItems(document, position) {
    const linePrefix = document.lineAt(position.line).text.slice(0, position.character).trimEnd();
    const isMember = linePrefix.endsWith(".") || linePrefix.endsWith("?.");
    const syms = documentSymbols.get(document.uri.toString()) || [];
    const items = [];
    const seen = new Set();

    if (isMember) {
      for (const s of syms) {
        for (const m of s.methods || []) {
          if (seen.has(m.name)) continue;
          seen.add(m.name);
          const item = new vscode.CompletionItem(m.name, vscode.CompletionItemKind.Method);
          item.detail = m.signature;
          items.push(item);
        }
      }
      for (const bm of availableMethods(document.getText())) {
        if (seen.has(bm)) continue;
        seen.add(bm);
        items.push(new vscode.CompletionItem(bm, vscode.CompletionItemKind.Method));
      }
      return items;
    }

    for (const s of syms) {
      const kindMap = {
        struct: vscode.CompletionItemKind.Struct,
        enum: vscode.CompletionItemKind.Enum,
        interface: vscode.CompletionItemKind.Interface,
        capability: vscode.CompletionItemKind.Module,
        fn: vscode.CompletionItemKind.Function,
        const: vscode.CompletionItemKind.Constant
      };
      const item = new vscode.CompletionItem(s.name, kindMap[s.kind] || vscode.CompletionItemKind.Variable);
      item.detail = s.detail || s.signature;
      items.push(item);
    }
    return items;
  }
}

/**
 * Schedules a debounced live typecheck for `doc`.
 * @param {vscode.TextDocument} doc
 */
function scheduleCheck(doc) {
  if (!isRustScriptDocument(doc)) return;

  const config = vscode.workspace.getConfiguration("rustscript", doc.uri);
  if (!config.get("checkOnType", true)) return;

  const key = doc.uri.toString();
  const existing = pendingTimers.get(key);
  if (existing) clearTimeout(existing);

  const timer = setTimeout(() => {
    pendingTimers.delete(key);
    checkDocument(doc);
  }, DEBOUNCE_MS);

  pendingTimers.set(key, timer);
}

/**
 * Runs an `rsc` subcommand (`test` or `run`) in the RustScript output channel.
 * @param {"test" | "run"} subcommand
 * @param {vscode.Uri | undefined} targetUri
 */
async function runRscSubcommand(subcommand, targetUri) {
  let doc = null;
  if (targetUri) {
    doc = vscode.workspace.textDocuments.find((d) => d.uri.toString() === targetUri.toString()) || null;
    if (!doc) {
      try {
        doc = await vscode.workspace.openTextDocument(targetUri);
      } catch (_) {
        doc = null;
      }
    }
  } else if (vscode.window.activeTextEditor) {
    doc = vscode.window.activeTextEditor.document;
  }

  if (!doc || !isRustScriptDocument(doc)) {
    vscode.window.showWarningMessage("Open a RustScript (.rsx) file first.");
    return;
  }

  if (doc.isDirty) {
    await doc.save();
  }

  const rscBin = resolveRscPath(doc.uri);
  const filePath = doc.uri.fsPath;
  const cwd = getWorkspaceRoot(doc.uri) || path.dirname(filePath);
  const fileName = path.basename(filePath);

  outputChannel.clear();
  outputChannel.show(true);
  outputChannel.appendLine(`> ${rscBin} ${subcommand} ${filePath}\n`);

  execFile(rscBin, [subcommand, filePath], { cwd, maxBuffer: 4 * 1024 * 1024 }, (err, stdout, stderr) => {
    if (stdout) outputChannel.appendLine(stdout.trimEnd());
    if (stderr) outputChannel.appendLine(stderr.trimEnd());

    if (!err) {
      const okMsg =
        subcommand === "test"
          ? `RustScript tests passed for ${fileName}`
          : `RustScript run completed for ${fileName}`;
      vscode.window.showInformationMessage(okMsg);
    } else if (err.code === "ENOENT") {
      vscode.window.showErrorMessage(
        "Could not find `rsc`. Set `rustscript.rscPath` or build `target/release/rsc`."
      );
    } else {
      const failMsg =
        subcommand === "test"
          ? `RustScript tests failed for ${fileName} (see Output -> RustScript)`
          : `RustScript run failed for ${fileName} (see Output -> RustScript)`;
      vscode.window.showErrorMessage(failMsg);
    }
  });
}

/**
 * CodeLens provider placing `▶ Run RustScript Tests` above `test "..." {` blocks.
 */
class RustScriptTestCodeLensProvider {
  /**
   * @param {vscode.TextDocument} document
   * @returns {vscode.CodeLens[]}
   */
  provideCodeLenses(document) {
    if (!isRustScriptDocument(document)) return [];

    const lenses = [];
    const testPattern = /^\s*test\s+"((?:[^"\\]|\\.)*)"\s*\{/;

    for (let line = 0; line < document.lineCount; line++) {
      const text = document.lineAt(line).text;
      if (testPattern.test(text)) {
        const range = new vscode.Range(line, 0, line, text.length);
        lenses.push(
          new vscode.CodeLens(range, {
            title: "▶ Run RustScript Tests",
            tooltip: "Run all test blocks in this .rsx file with rsc test",
            command: "rustscript.runTests",
            arguments: [document.uri]
          })
        );
      }
    }

    return lenses;
  }
}

/**
 * CodeAction provider offering Quick Fixes for `rsc` diagnostics with fix metadata.
 */
class RustScriptCodeActionProvider {
  /**
   * @param {vscode.TextDocument} document
   * @param {vscode.Range} range
   * @param {vscode.CodeActionContext} context
   * @returns {vscode.CodeAction[]}
   */
  provideCodeActions(document, range, context) {
    if (!isRustScriptDocument(document)) return [];

    const actions = [];
    for (const diag of context.diagnostics) {
      const fix = diagnosticFixes.get(diag);
      if (!fix) continue;

      const startLine = Math.max(0, (Number(fix.start_line) || 1) - 1);
      const startCol = Math.max(0, (Number(fix.start_col) || 1) - 1);
      const endLine = Math.max(startLine, (Number(fix.end_line || fix.start_line) || 1) - 1);
      const endCol = Math.max(0, (Number(fix.end_col || fix.start_col) || 1) - 1);

      const fixRange = new vscode.Range(startLine, startCol, endLine, endCol);
      const replacement = typeof fix.replacement === "string" ? fix.replacement : "";
      const trimmedReplacement = replacement.trim();

      const action = new vscode.CodeAction(
        `Apply rsc fix: insert \`${trimmedReplacement}\``,
        vscode.CodeActionKind.QuickFix
      );
      action.diagnostics = [diag];
      action.isPreferred = true;
      action.edit = new vscode.WorkspaceEdit();
      action.edit.replace(document.uri, fixRange, replacement);

      actions.push(action);
    }

    return actions;
  }
}

/**
 * Extension activation entry point.
 * @param {vscode.ExtensionContext} context
 */
function activate(context) {
  diagnosticCollection = vscode.languages.createDiagnosticCollection("rustscript");
  outputChannel = vscode.window.createOutputChannel("RustScript");
  statusBarItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 100);
  statusBarItem.command = "rustscript.checkFile";

  context.subscriptions.push(
    diagnosticCollection,
    outputChannel,
    statusBarItem,
    vscode.languages.registerCodeLensProvider(
      { language: "rustscript", scheme: "file" },
      new RustScriptTestCodeLensProvider()
    ),
    vscode.languages.registerCodeActionsProvider(
      { language: "rustscript", scheme: "file" },
      new RustScriptCodeActionProvider(),
      {
        providedCodeActionKinds: [vscode.CodeActionKind.QuickFix]
      }
    ),
    vscode.languages.registerDocumentFormattingEditProvider(
      { language: "rustscript" },
      new RustScriptFormattingProvider()
    ),
    vscode.languages.registerHoverProvider(
      { language: "rustscript" },
      new RustScriptHoverProvider()
    ),
    vscode.languages.registerDefinitionProvider(
      { language: "rustscript" },
      new RustScriptDefinitionProvider()
    ),
    vscode.languages.registerCompletionItemProvider(
      { language: "rustscript" },
      new RustScriptCompletionProvider(),
      "."
    ),
    vscode.commands.registerCommand("rustscript.formatDocument", async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor || !isRustScriptDocument(editor.document)) return;
      await vscode.commands.executeCommand("editor.action.formatDocument");
    }),
    vscode.commands.registerCommand("rustscript.checkFile", async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor || !isRustScriptDocument(editor.document)) {
        vscode.window.showWarningMessage("Open a RustScript (.rsx) file first.");
        return;
      }
      await checkDocument(editor.document);
    }),
    vscode.commands.registerCommand("rustscript.runTests", (uri) => runRscSubcommand("test", uri)),
    vscode.commands.registerCommand("rustscript.runFile", (uri) => runRscSubcommand("run", uri)),
    vscode.workspace.onDidOpenTextDocument((doc) => {
      if (isRustScriptDocument(doc)) checkDocument(doc);
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (isRustScriptDocument(doc)) checkDocument(doc);
    }),
    vscode.workspace.onDidChangeTextDocument((event) => {
      if (isRustScriptDocument(event.document) && event.contentChanges.length > 0) {
        scheduleCheck(event.document);
      }
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      const key = doc.uri.toString();
      const timer = pendingTimers.get(key);
      if (timer) {
        clearTimeout(timer);
        pendingTimers.delete(key);
      }
      checkGenerations.delete(key);
      documentSymbols.delete(key);
      diagnosticCollection.delete(doc.uri);
    }),
    vscode.window.onDidChangeActiveTextEditor((editor) => {
      if (editor && isRustScriptDocument(editor.document)) {
        checkDocument(editor.document);
      } else {
        statusBarItem.hide();
      }
    })
  );

  // Check already-open .rsx documents on activation
  for (const doc of vscode.workspace.textDocuments) {
    if (isRustScriptDocument(doc)) {
      checkDocument(doc);
    }
  }
  if (!vscode.window.activeTextEditor || !isRustScriptDocument(vscode.window.activeTextEditor.document)) {
    statusBarItem.hide();
  }
}

function deactivate() {
  for (const timer of pendingTimers.values()) {
    clearTimeout(timer);
  }
  pendingTimers.clear();
  checkGenerations.clear();
}

module.exports = {
  activate,
  deactivate
};
