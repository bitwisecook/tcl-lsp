# VS Code / CLI bundle parity (group 13)

## First run: every field except generatedAt, on simple.tcl (07f05667)

MOCHA_GREP='setDialect returns success|generateIssueReport opens' make test-ext-partition (TCL_LSP_TEST_PARTITION=3/3, debug binaries)
diff <(cli bundle) <(editor bundle), keys sorted:
```
39c39
<      "tier": "default"
---
>      "tier": "session"
43c43
<    "evidence": "no tier named a dialect; the server's default environment",
---
>    "evidence": "the session dialect (tcl-lsp.setDialect)",
45c45
<    "tier": "default"
---
>    "tier": "session"
135c135
<   "diagnosticsOrigin": null,
---
>   "diagnosticsOrigin": "liveSession",
```

- tier session: commandExecution.test 'tcl-lsp.setDialect returns success status' sets tcl8.6 earlier in the same host; set_dialect_command has no undo.
- diagnosticsOrigin: the editor has a cached diagnostic result for the revision; the CLI host reported before any diagnostic ran.

## Fix
- tcl report pulls textDocument/diagnostic after didOpen (issue_report/local.rs).
- Parity test uses dialect-directive84.tcl (directive tier outranks session), pulls diagnostics first, compares every field except generatedAt.

## Red: a_file_report_describes_a_diagnosed_revision with local.rs reverted
```
             at ./tests/report.rs:600:5
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 14 filtered out; finished in 1.61s
```

## Green
```
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 17.10s
VS Code partition 3 (b82d53f6, debug binaries):
    ✔ tcl-lsp.generateIssueReport returns the report and its bundle (87ms)
    ✔ tclLsp.generateIssueReport is registered
    ✔ generateIssueReport opens the report for the active document (181ms)
    ✔ generateIssueReport gives the CLI's bundle for the same file and position (6324ms)
  503 passing (4m)
exit 0
```
