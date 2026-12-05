# Item 286 — move the analysis database to tcl-db

[Plan](../../plan.md) · [Step 13 design](../../../../design/compiler/crate-split/13-unit-and-db.md)

`tcl-db` owns the analysis database. `tcl-lsp-session` memoises semantic
tokens, outlines and folding ranges over the retained inputs. Standalone
token analysis lives in `tcl-ide-tokens`. The project source-path policy
moves to `tcl-binding` without changing path rules.

The server uses the renamed database. The CLI's `find-legacy` command and
MCP's facts-only commands use its in-memory analysis entry, passing the
installed SpecTcl pack key. The full project batch constructor and callers
with their own analysis options still follow the shared-input work in step
14. The integration crate is now `tcl-db-it`.

`cargo tree --locked -p tcl-db -e normal` excludes `tcl-lsp-core`. The
server, CLI and MCP each list `tcl-db` as a direct normal dependency.
`rust/tcl-lsp-db` is absent. The module ledger reports zero back-edges.
The root and host lockfiles, CI path classifiers and smoke manifest
resolve the renamed packages.

Strict workspace Clippy and all 50 `make xtask-gates` checks passed after
the move. The crate-layer block was regenerated after resolving the two
LSP host lockfiles. `cargo deny check bans` also passed. The installer
smoke, format and editor checks ran during `make prep-pr`; the Cargo
smoke run is still building its selected test binaries.
