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
- **Claude Code**: `/irule-validate`, `/tcl-validate`, `/irule-review`.
- **VS Code chat**: `@irule /validate`, `@tcl /validate`, `@irule /review`.
- **Settings**: Individual diagnostic codes can be toggled via `tclLsp.diagnostics.<CODE>`. Whole files can be excluded from diagnostics with `tclLsp.diagnostics.exclude` glob patterns — in editor settings or the `[diagnostics] exclude` key of the layered config file — see [How to exclude files from diagnostics](../kcs-howto-exclude-files-from-diagnostics.md).

### Run diagnostics in CI

These options work with `tcl diag` and `tcl lint`.

- **Choose what fails the build:** `--fail-on error` exits 1 only for errors. The other levels are `warning` (the default), `info`, `hint` and `none`. The report still lists every finding.
- **Export SARIF:** `--format sarif` writes SARIF 2.1.0 with source ranges and paths relative to the repository. A fix is included only when the edit is proven not to change behaviour. `--path-prefix source` adds a directory in front of each path.
- **Check piped input:** pass `-` to read standard input, and `--stdin-name input.tcl` to name it in the report.
- **Report only what changed:** save a JSON or SARIF report, then pass it to a later run with `--baseline FILE`. The comparison lists added, resolved and changed findings. The failure level applies to added findings and to the new side of changed ones.
- **Audit suppressions:** `--ignore-source-suppressions` reports findings that `# noqa` and `# tcl-lsp: disable=` comments hide. `--disable` still applies. `--show-suppressed` lists hidden findings with the reason for each.
- **Scan other extensions:** `--extension .custom` replaces the standard set for directory scans. Repeat it for more than one. `--no-recursive` stays in the top directory.

## Operational context

The analyser produces diagnostics in categories: errors (E-codes), security (S-codes), taint (T-codes), performance/style (W-codes), and optimiser suggestions (O-codes). Diagnostics are published on every document change via the LSP `textDocument/publishDiagnostics` notification (the default push model).

On Tcl 9, a `set` write to a variable proved constant produces `E007` at the variable name. [Write to a constant](../codes/kcs-diagnostic-e007-write-to-constant.md)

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
