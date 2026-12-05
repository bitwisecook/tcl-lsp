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

The package and direct consumer edges resolve in Cargo metadata.
Compilation and the full gates are pending.
