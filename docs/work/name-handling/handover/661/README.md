# Item 661 — diagnostics unit dependency

[Plan](../../plan.md) · [Step 12 design](../../../../design/compiler/crate-split/12-diagnostics-optimiser.md)

`tcl-diagnostics` depends directly on `tcl-unit` for unit builds and queries.
Diagnostic consumers with no unit reads have lost their obsolete direct
compiler dependency. The ordinary dependency cone contains `tcl-unit` and
has 74 packages including the root. The old compiler package and the
catalogue are absent.
