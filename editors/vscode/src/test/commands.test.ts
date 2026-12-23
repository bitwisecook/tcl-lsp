// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

import * as assert from "assert";
import * as fs from "fs";
import { execFileSync } from "child_process";
import * as vscode from "vscode";
import { LanguageClient } from "vscode-languageclient/node";
import { activate, getDocUri, scaledTimeout } from "./helper";

interface TclLspApi {
  getClient(): LanguageClient;
}

suite("Command Registration", () => {
  const allCommands = [
    "tclLsp.restartServer",
    "tclLsp.selectDialect",
    "tclLsp.exportConfig",
    "tclLsp.generateIssueReport",
    "tclLsp.showIndexStatus",
    "tclLsp.optimiseDocument",
    "tclLsp.showOptimisations",
    "tclLsp.fixAllSafeIssues",
    "tclLsp.toggleDiagnostics",
    "tclLsp.toggleOptimiser",
    "tclLsp.toggleAi",
    "tclLsp.formatDocument",
    "tclLsp.minifyDocument",
    "tclLsp.unminifyError",
    "tclLsp.escapeSelection",
    "tclLsp.unescapeSelection",
    "tclLsp.base64EncodeSelection",
    "tclLsp.base64DecodeSelection",
    "tclLsp.copyFileAsBase64",
    "tclLsp.copyFileAsGzipBase64",
    "tclLsp.insertPackageRequire",
    "tclLsp.scaffoldPackageStarter",
    "tclLsp.insertIruleEventSkeleton",
    "tclLsp.insertTemplateSnippet",
    "tclLsp.runRuntimeValidation",
    "tclLsp.openCompilerExplorer",
    "tclLsp.openBigipProfiler",
    "tclLsp.openSpecStudio",
    "tclLsp.openTkPreview",
    "tclLsp.insertIrule",
    "tclLsp.applyFix",
    "tclLsp.translateXc",
    "tclLsp.extractRule",
    "tclLsp.extractRulePick",
    "tclLsp.extractAllRules",
    "tclLsp.extractLinkedObjects",
    "tclLsp.renamePartition",
    "tclLsp.renameSymbolAtPosition",
    "tclLsp.generateDocstring",
  ];

  let registeredCommands: string[];

  suiteSetup(async function () {
    this.timeout(scaledTimeout(60_000));
    // Ensure the extension is activated before querying commands.
    await activate(getDocUri("simple.tcl"));
    registeredCommands = await vscode.commands.getCommands(true);
  });

  for (const cmd of allCommands) {
    test(`${cmd} is registered`, () => {
      assert.ok(registeredCommands.includes(cmd), `Command '${cmd}' should be registered`);
    });
  }

  test("generateIssueReport opens the report for the active document", async function () {
    this.timeout(scaledTimeout(60_000));
    const source = await vscode.workspace.openTextDocument(getDocUri("simple.tcl"));
    const editor = await vscode.window.showTextDocument(source);
    editor.selection = new vscode.Selection(2, 6, 2, 6);
    const report = (await vscode.commands.executeCommand("tclLsp.generateIssueReport")) as
      | {
          markdown: string;
          bundle: { request: { file: string; position: unknown } };
          notice: string;
        }
      | undefined;
    assert.ok(report, "the command returns the report it opened");
    try {
      assert.deepStrictEqual(report.bundle.request.position, { line: 2, character: 6 });
      const opened = vscode.window.activeTextEditor?.document;
      assert.ok(opened, "the report is open");
      assert.strictEqual(opened.isUntitled, true, "the report is not written anywhere");
      assert.strictEqual(opened.languageId, "markdown");
      assert.strictEqual(opened.getText(), report.markdown);
      assert.match(report.notice, /review it before posting/i);
      assert.match(report.notice, /source/i);
    } finally {
      await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    }
  });

  // The file names its dialect, so a session dialect an earlier test set
  // cannot make the two surfaces resolve it differently. Both diagnose the
  // revision before reporting it: the CLI host pulls once it has opened the
  // file, and so does this test.
  test("generateIssueReport gives the CLI's bundle for the same file and position", async function () {
    this.timeout(scaledTimeout(60_000));
    const cli = process.env.TCL_REPORT_TEST_CLI;
    assert.ok(cli && fs.existsSync(cli), "Set TCL_REPORT_TEST_CLI to the built tcl CLI binary");
    const root = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
    assert.ok(root, "the test workspace must be open");
    const source = await vscode.workspace.openTextDocument(getDocUri("dialect-directive84.tcl"));
    const editor = await vscode.window.showTextDocument(source);
    editor.selection = new vscode.Selection(1, 1, 1, 1);
    const client = (
      vscode.extensions.getExtension("bitwisecook.tcl-lsp")?.exports as TclLspApi
    ).getClient();
    await client.sendRequest("textDocument/diagnostic", {
      textDocument: { uri: source.uri.toString() },
    });
    const report = (await vscode.commands.executeCommand("tclLsp.generateIssueReport")) as
      { bundle: Record<string, unknown> } | undefined;
    assert.ok(report, "the command returns the report it opened");
    try {
      const markdown = execFileSync(cli, ["report", `${source.uri.fsPath}:2:2`, "--root", root], {
        cwd: root,
        encoding: "utf8",
      });
      const match = markdown.match(/\n## Bundle\n\s*```json\n([\s\S]*?)\n```/);
      assert.ok(match, "the CLI must emit a JSON bundle");
      const cliBundle = JSON.parse(match[1]) as Record<string, unknown>;
      const editorBundle = { ...report.bundle };
      assert.ok("generatedAt" in cliBundle && "generatedAt" in editorBundle);
      delete cliBundle.generatedAt;
      delete editorBundle.generatedAt;
      assert.strictEqual(
        (editorBundle.environment as { dialect: { tier: string } }).dialect.tier,
        "directive",
      );
      assert.deepStrictEqual(
        editorBundle,
        cliBundle,
        "every bundle field except generatedAt must match",
      );
    } finally {
      await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    }
  });

  test("toggleDiagnostics toggles the feature setting", async () => {
    const before = vscode.workspace
      .getConfiguration("tclLsp.features")
      .get<boolean>("diagnostics", true);
    try {
      await vscode.commands.executeCommand("tclLsp.toggleDiagnostics");
      // Re-fetch configuration to see the updated value.
      const after = vscode.workspace
        .getConfiguration("tclLsp.features")
        .get<boolean>("diagnostics");
      assert.strictEqual(after, !before, "diagnostics should be toggled");
    } finally {
      // Toggle commands write with undefined target; restore at same scope.
      await vscode.workspace
        .getConfiguration("tclLsp.features")
        .update("diagnostics", before, undefined);
    }
  });

  test("toggleOptimiser toggles the optimiser.enabled setting", async () => {
    const before = vscode.workspace
      .getConfiguration("tclLsp.optimiser")
      .get<boolean>("enabled", true);
    try {
      await vscode.commands.executeCommand("tclLsp.toggleOptimiser");
      const after = vscode.workspace.getConfiguration("tclLsp.optimiser").get<boolean>("enabled");
      assert.strictEqual(after, !before, "optimiser should be toggled");
    } finally {
      await vscode.workspace
        .getConfiguration("tclLsp.optimiser")
        .update("enabled", before, undefined);
    }
  });

  test("toggleAi toggles the ai.enabled setting", async () => {
    const before = vscode.workspace.getConfiguration("tclLsp.ai").get<boolean>("enabled", true);
    try {
      await vscode.commands.executeCommand("tclLsp.toggleAi");
      const after = vscode.workspace.getConfiguration("tclLsp.ai").get<boolean>("enabled");
      assert.strictEqual(after, !before, "AI features should be toggled");
    } finally {
      await vscode.workspace.getConfiguration("tclLsp.ai").update("enabled", before, undefined);
    }
  });

  test("formatDocument executes without error on a Tcl file", async () => {
    // Use an untitled document to avoid leaking state into other suites.
    const doc = await vscode.workspace.openTextDocument({
      language: "tcl",
      content: "set x 10\n",
    });
    await vscode.window.showTextDocument(doc);
    // Should not throw
    await vscode.commands.executeCommand("tclLsp.formatDocument");
  });
});
