// Standalone desktop integration probe; requires an existing VS Code test host.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { createRequire } = require('node:module');
const { runTests } = createRequire(path.join(process.env.TCL_PARITY_EXTENSION || '', 'package.json'))('@vscode/test-electron');
for (const key of ['TCL_PARITY_EXTENSION', 'TCL_LSP_SERVER_BIN', 'TCL_REPORT_TEST_CLI', 'TCL_PARITY_VSCODE']) {
  if (!process.env[key] || !fs.existsSync(process.env[key])) throw new Error(`${key} must name an existing path`);
}
const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'tcl-report-ui-'));
const root = path.join(scratch, 'workspace');
fs.mkdirSync(root);
fs.mkdirSync(path.join(scratch, 'config'));
fs.writeFileSync(path.join(root, '.tcl-lsp.ini'), '[formatting]\nmax_line_length = 97\n');
fs.writeFileSync(path.join(root, 'main.tcl'), 'proc greet {name} { return "hello $name" }\ngreet world\n');
(async () => {
  try {
    await runTests({
      vscodeExecutablePath: process.env.TCL_PARITY_VSCODE,
      extensionDevelopmentPath: process.env.TCL_PARITY_EXTENSION,
      extensionTestsPath: path.join(__dirname, 'suite.cjs'),
      launchArgs: [root, '--disable-extensions', `--user-data-dir=${path.join(scratch, 'user-data')}`],
      extensionTestsEnv: {
        ...process.env,
        XDG_CONFIG_HOME: path.join(scratch, 'config'),
        TCL_LSP_INDEX_CACHE_DISABLE: '1',
        TCL_PARITY_ROOT: root,
      },
    });
  } finally { fs.rmSync(scratch, { recursive: true, force: true }); }
})().catch(err => { console.error(err); process.exitCode = 1; });
