# KCS: feature — Diagnostics

> **Audience:** User
> **Type:** Functionality

## Summary

Errors, warnings, security, taint tracking, and style checks shown as you type.

## Applies to

all-editors, MCP, Claude skill, diagnostic, warning

## How to use

- **Editor**: Diagnostics appear automatically as squiggly underlines. Hover for details.
- **MCP**: `analyze` (full analysis), `validate` (categorised report), `review` (security-focused).
- Run `tcl diag --fail-on error` or `tcl lint --fail-on error` to fail CI on errors while printing warnings and other findings.
- Use `--format sarif` with `tcl diag`, `tcl lint`, or `f5 irule lint` to export source ranges and repository-relative paths. Use `--stdin-name input.tcl` to name piped input and `--path-prefix source` to prepend a directory to the reported paths. `--fail-on warning` fails CI on warnings or errors with exit status 1.
- Use `--show-suppressed` to see suppression reasons. Use `--ignore-source-suppressions` to audit findings hidden by `# noqa` or `# tcl-lsp: disable=` comments. Invocation filters still apply during the audit.
- Pass `--disable W123,IRULE2005` to filter unresolved commands and BIG-IP security advisories for one lint run.
- Pass files and directories together in scan order. Use `--extension .custom` to select a custom filename extension for directory scans, and repeat the flag to select additional extensions. Use `--no-recursive` to scan only the immediate files.
- Save a lint report as JSON or SARIF, then pass it to a later run with `--baseline FILE`. The comparison lists added, resolved, and changed findings, including both locations for a move. The failure threshold applies to added findings and the new side of changed findings.
- **Claude Code**: `/irule-validate`, `/tcl-validate`, `/irule-review`.
- **VS Code chat**: `@irule /validate`, `@tcl /validate`, `@irule /review`.
- **Settings**: Individual diagnostic codes can be toggled via `tclLsp.diagnostics.<CODE>`. Whole files can be excluded from diagnostics with `tclLsp.diagnostics.exclude` glob patterns — in editor settings or the `[diagnostics] exclude` key of the layered config file — see [How to exclude files from diagnostics](../kcs-howto-exclude-files-from-diagnostics.md).

## Operational context

The analyser produces diagnostics in categories: errors (E-codes), security (S-codes), taint (T-codes), performance/style (W-codes), and optimiser suggestions (O-codes). Diagnostics are published on every document change via the LSP `textDocument/publishDiagnostics` notification (the default push model).

Files matching a `tclLsp.diagnostics.exclude` glob (per workspace folder, gitignore-style) publish an empty diagnostic set instead — every other feature (hover, navigation, formatting, indexing) keeps working on them.

The server also answers pull-model requests — `textDocument/diagnostic` for one document and `workspace/diagnostic` for the whole workspace — from the same cache, for clients that request them directly. Pull is not a user setting: switching delivery models changes the capability advertised during `initialize`, so it must be agreed by the client and server for a fresh session. Push publication remains the editor default.

## Failure modes

- Diagnostics missing after a parse or analyser change.
- Duplicate diagnostics from overlapping passes.

## Example

![squiggly underlines and Problems panel](../../screenshots/01-diagnostics-overview.png)
![security and taint tracking diagnostics](../../screenshots/05-security-taint.png)
![style warning diagnostics](../../screenshots/08-style-warnings.png)

## Discoverability

- [KCS feature index](README.md)
- [LSP diagnostics publication](../../../docs/design/contracts/lsp-diagnostics-publication.md)
- [kcs-feature-cross-file-diagnostics.md](kcs-feature-cross-file-diagnostics.md) — how diagnostics account for procs and `package require`s in *other* files
- [kcs-howto-exclude-files-from-diagnostics.md](../kcs-howto-exclude-files-from-diagnostics.md) — suppress all diagnostics for files matching glob patterns
