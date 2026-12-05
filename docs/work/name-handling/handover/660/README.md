# Item 660 — native-plan unit dependency

[Plan](../../plan.md) · [Step 11 design](../../../../design/compiler/crate-split/11-tcl-native-plan.md)

`tcl-native-plan` depends directly on `tcl-unit`. Its AOT plan and integer
and escape proofs consume facts from the built unit. The ordinary dependency
cone contains `tcl-unit` and has 74 packages including the root. The old
compiler package and the catalogue are absent.

With a warm `cargo test -p tcl-codegen --no-run`, appending one anonymous
constant to `tcl-diagnostics/src/analyser/bounds_checks.rs` rebuilt zero
crates in 0.37 s with four Cargo jobs. Item 256 recorded three crates and
1 min 10 s for the same selection and analyser edit. The temporary edit was
removed after the measurement.
