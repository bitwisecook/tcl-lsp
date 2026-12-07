// Executed inside a fresh desktop VS Code extension host, not a mock client.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const vscode = require('vscode');

exports.run = async function () {
  const root = process.env.TCL_PARITY_ROOT;
  const cli = process.env.TCL_REPORT_TEST_CLI;
  const uri = vscode.Uri.file(path.join(root, 'main.tcl'));
  const ext = vscode.extensions.getExtension('bitwisecook.tcl-lsp');
  assert.ok(ext, 'Tcl extension is installed in the test host');
  await ext.activate();
  const doc = await vscode.workspace.openTextDocument(uri);
  const editor = await vscode.window.showTextDocument(doc);
  editor.selection = new vscode.Selection(1, 2, 1, 2);
  // Configuration has no settle notification: observe the server's value.
  const deadline = Date.now() + 30000;
  let config;
  do {
    config = await vscode.commands.executeCommand('tcl-lsp.getEffectiveConfig', uri.toString());
    if (config?.line_length === 97) break;
    await new Promise(resolve => setTimeout(resolve, 50));
  } while (Date.now() < deadline);
  assert.equal(config?.line_length, 97, 'project INI must be applied by the editor server');
  assert.deepEqual(vscode.workspace.textDocuments.filter(d => d.languageId === 'tcl').map(d => d.uri.toString()), [uri.toString()]);
  const report = await vscode.commands.executeCommand('tclLsp.generateIssueReport');
  assert.ok(report?.bundle && report.markdown, 'the real editor command returned a report');
  assert.equal(vscode.window.activeTextEditor?.document.isUntitled, true);
  assert.equal(vscode.window.activeTextEditor?.document.getText(), report.markdown);
  assert.match(report.notice, /review it before posting/i);
  assert.equal(report.bundle.settings.effective.line_length, 97);
  assert.deepEqual(report.bundle.request.position, { line: 1, character: 2 });
  const markdown = execFileSync(cli, ['report', `${uri.fsPath}:2:3`, '--root', root], {
    cwd: root, encoding: 'utf8', env: process.env, timeout: 60000,
  });
  const match = markdown.match(/\n## Bundle\n\s*```json\n([\s\S]*?)\n```/);
  assert.ok(match, 'CLI output contains the final JSON bundle');
  const actual = { ...report.bundle };
  const expected = JSON.parse(match[1]);
  assert.equal(expected.settings.effective.line_length, 97);
  assert.ok('index' in actual && 'index' in expected && 'generatedAt' in actual && 'generatedAt' in expected);
  delete actual.generatedAt;
  delete expected.generatedAt;
  // Deliberately retain index and every other field: this tests the literal issue criterion.
  assert.deepEqual(actual, expected, 'fresh desktop and CLI bundles differ beyond timestamp');
  assert.ok(fs.existsSync(uri.fsPath));
};
