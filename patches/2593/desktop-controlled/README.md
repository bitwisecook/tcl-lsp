# Controlled desktop parity probe for #2593

This standalone test launches a fresh VS Code desktop extension host with a new
workspace, no prior settings, persistence disabled, one synthetic Tcl document,
and a non-default project formatting width. It invokes the actual palette
command and the real CLI and compares every bundle field except `generatedAt`,
including index. Use server and CLI binaries built from the same commit, profile
and features; both inherit the same isolated XDG config and index-disable flag.

From an environment with Node 26+, an existing VS Code test-electron host and
X display (or xvfb-run), run:

```sh
TCL_PARITY_EXTENSION=/absolute/path/to/editors/vscode \
TCL_LSP_SERVER_BIN=/absolute/path/to/tcl-lsp-server \
TCL_REPORT_TEST_CLI=/absolute/path/to/tcl \
TCL_PARITY_VSCODE=/absolute/path/to/code \
xvfb-run -a node /tmp/tcl-since-225/2593/desktop-controlled/run.cjs
```

Compile the extension and ensure the test-electron VS Code executable is already
cached beforehand. `runTests` is given an explicit VS Code executable and cannot download one. The test
fails explicitly if any required executable is missing. This is a draft and has not run.
A pass establishes parity in this controlled fixture only: open editor buffers,
changed settings, cache state, prior activity, and diagnostics timing in a real
session can legitimately produce different evidence. A failure is useful: do
not drop `index` or silently narrow the comparison. The index snapshot precedes
report output calculation and may reflect different prior diagnostic timing;
that is the exact issue between literal parity and session-evidence semantics.
