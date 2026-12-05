# Item 662 — optimiser unit dependency

[Plan](../../plan.md) · [Step 12 design](../../../../design/compiler/crate-split/12-diagnostics-optimiser.md)

`tcl-optimiser` depends directly on `tcl-unit` for whole-unit facts and
source reads. Its allowed foundations name the unit. The ordinary dependency
cone contains `tcl-unit` and has 73 packages including the root. It excludes
the old compiler package, diagnostics and the catalogue.
