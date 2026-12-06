# Item 661 — diagnostics unit dependency

[Plan](../../plan.md) · [Step 12 design](../../../../design/compiler/crate-split/12-diagnostics-optimiser.md)

`tcl-diagnostics` depends directly on `tcl-unit` for unit builds and queries.
Diagnostic consumers with no unit reads have lost their obsolete direct
compiler dependency. The ordinary dependency cone contains `tcl-unit` and
has 74 packages including the root. The old compiler package and the
catalogue are absent.

A one-line edit to `analyser/diagnostics/widget_command.rs` under a warm
`cargo test -p tcl-diagnostics -p tcl-codegen -p tcl-compile --no-run`
rebuilt `tcl-diagnostics` and `tcl-compile` in 5.71 s. The driver has a
dev-dependency on diagnostics for shared WASM test helpers. Cargo rebuilt
zero units of `tcl-codegen`.
