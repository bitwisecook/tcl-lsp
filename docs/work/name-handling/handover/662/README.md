# Item 662 — optimiser unit dependency

[Plan](../../plan.md) · [Step 12 design](../../../../design/compiler/crate-split/12-diagnostics-optimiser.md)

`tcl-optimiser` depends directly on `tcl-unit` for whole-unit facts and
source reads. Its allowed foundations name the unit. The ordinary dependency
cone contains `tcl-unit` and has 73 packages including the root. It excludes
the old compiler package, diagnostics and the catalogue.

A one-line edit to `tcl-unit/src/compilation_unit.rs` rebuilt `tcl-unit` and
`tcl-optimiser` in 4.65 s under a warm `cargo test -p tcl-optimiser --lib
--no-run` with four Cargo jobs. The temporary edit was removed after the
measurement.
