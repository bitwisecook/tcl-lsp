# KCS: feature — Issue Report

> **Audience:** User
> **Type:** Functionality

## Summary

Write one Markdown file to paste into a bug report: the tcl-lsp build, the dialect and how it was picked, the settings in effect, every file the analysis read for your file and why, and what the server answered. `tcl report --replay` rebuilds the workspace from a report and checks the server still answers the same way.

## Applies to

VS Code, all-editors, tcl-lsp CLI

## Question

What does the issue report contain, and how do I make one?

## How to use

### VS Code

Put the cursor where the problem shows, then run **Tcl: Generate Issue Report** from the Command Palette. The report opens in a new, unsaved Markdown tab. Read it, then save it or paste it into the issue. **Open New Issue** on the notice opens the bug-report form. With no Tcl file open, the report covers the workspace folder: its settings and dialect, and no files.

### Other editors

In JetBrains, use Find Action to run **Generate Tcl Issue Report**. In
Sublime Text, use **Tcl: Generate Issue Report**. Neovim's bundled
configuration provides `:TclIssueReport`. Zed, Helix, and Emacs can use
**Generate Tcl Issue Report** in the Tcl buffer's code-action menu.
[Editor commands and setup](../kcs-howto-reuse-the-workspace-index.md#clear-or-rebuild-indexes)

The LSP command `tcl-lsp.generateIssueReport` accepts the active file's URI
and optional zero-based cursor position. Clients can display its returned
Markdown or set `open: true` to open it through the native server.

### tcl-lsp CLI

```sh
tcl report src/main.tcl:12:5 -o report.md
```

`FILE:LINE:COL` puts the cursor at line 12, column 5, both counted from 1. Without a position the report has no references, definition, or hover. Without a file it covers the current directory as a workspace.

To check a report against this build:

```sh
tcl report --replay report.md
```

It prints `no differences` and exits 0, or prints a unified diff of the two bundles and exits 1.

## Options

- `--root DIR` — the workspace root. Paths are shown relative to it. By default it is the nearest directory above the file with a `.tcl-lsp.ini` or a `.git`, else the file's own directory.
- `--minimize CODE` (or `--minimise`) — report the smallest version of the file that still raises `CODE`, instead of the whole file. It is the reducer `tcl minimize` and **Create minimal repro** run, keeping your names as written.
- `--include-libraries` — include the text of library files too. By default they are listed by path, version, and hash.
- `--replay REPORT` — rebuild the workspace a report carries in a temporary directory, run the report again, and print the differences.
- `-o PATH` — write to a file instead of standard output.

## What the report contains

- **Summary** — the file, the tcl-lsp version and build profile, the dialect and the tier that chose it, file and unresolved counts, and diagnostic codes.
- **Environment** — the dialect, every tier checked on the way to it (`document`, `languageId`, `directive`, `shebang`, `content`, `filename`, `folder`, `session`, `ini`, `default`), with the evidence that decided, the library search path, the Tcl installations found, and the spec packs loaded.
- **Settings** — the effective settings, and the text of the project `.tcl-lsp.ini` and your user `config.ini` with any credential values removed.
- **Saved index** — whether persistence was active, the latest workspace scan's timing, restores and misses, library and SpecTcl cache counts, and the current workspace database's version and build. For an open file, the report records the origin of the latest diagnostic result and whether the open revision received a saved replay earlier in the session. Collect it from the affected editor session before clearing the cache. The CLI captures the session it starts.
  The scan's `saved` count appears when the background writer finishes.
- **Load tree** — every file the analysis read, in the order it first reached each one. Each edge says why: `source`, `package require` (with the version chosen and whether a `pkgIndex.tcl`, `tclpkg.tcl`, `.tm` module, spec pack, or the interpreter provided it), `auto_load` through a `tclIndex`, `namespace import`, `load` of a binary (listed, not read), or a definition found by the workspace scan or in an open editor. Each edge gives the line, column, and the word as written, and whether the file was read, was already loaded (a repeat or a cycle), or could not be found and why: a dynamic path, a missing package, a version conflict, a file outside the workspace, or a missing file.
- **Files** — the full text of the named file and every workspace file in its load tree, including the index files that declare packages.
- **Outputs** — diagnostics and code lenses; with a position, references, definition, and hover.
- **Bundle** — all of the above as one `json` block, which `--replay` reads.

## Privacy

The report holds the source of the named file and of the workspace files its load tree reads. It holds no other workspace file. Paths are made relative to the workspace, and your home directory becomes `~`. A file outside both is named by a number and its file name, and a hover that would quote such a file is left out. Environment variables and credentials are never included. Review the report before you post it.

## Failure modes

- Replay compares the analysis in a temporary workspace and uses a fresh cache directory. The original session's index observations are diagnosis evidence for the report reader.
- A replay of a report that depends on files outside its load tree can differ in reference counts and code lenses, because those files are not carried.
- A path that led out of the workspace may lead nowhere in a replay. The replay then says which word it did not compare.
- A replay lists a binary the report named, but cannot reproduce its contents.
- Editor settings are part of the report. A report from VS Code and one from the CLI match only when the settings in effect match.

## Example

```text
main.tcl
  3:8 source [file join [file dirname [info script]] lib util.tcl] → lib/util.tcl
    3:8 source [file join [file dirname [info script]] .. main.tcl] → main.tcl (already loaded: cycle)
  4:1 package require greeter 1.0 → pkgs/greeter/greeter.tcl [greeter 1.2 via pkgIndex pkgs/greeter/pkgIndex.tcl]
  5:1 package require text::fmt → modules/text/fmt-0.3.tm [text::fmt 0.3 via module modules/text/fmt-0.3.tm]
  6:1 package require Tcl 8.6 → Tcl 8.6 via interpreter (provided, no file)
  7:8 source ${::env(EXTRA)} → unresolved: dynamicPath
  8:1 auto_load helper_from_index → auto/helpers.tcl [auto/tclIndex]
```

The load tree of a report: `lib/util.tcl` sources `main.tcl` back, so that edge stops as a cycle, and the `source` of an environment variable cannot be followed.

![tcl report: the summary, how the dialect was picked, and the load tree](../../screenshots/33-issue-report.png)

## Related

- [KCS feature index](README.md)
- [Dialect Selection](kcs-feature-dialect-selection.md)
- [Unified Tcl Verb CLI](kcs-feature-tcl-verb-cli.md)
- [Issue report contract](../../design/contracts/issue-report.md)
