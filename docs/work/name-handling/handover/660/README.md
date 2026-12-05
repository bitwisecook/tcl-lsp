# Item 660 — native-plan unit dependency

[Plan](../../plan.md) · [Step 11 design](../../../../design/compiler/crate-split/11-tcl-native-plan.md)

`tcl-native-plan` depends directly on `tcl-unit`. Its AOT plan and integer
and escape proofs consume facts from the built unit. The ordinary dependency
cone contains `tcl-unit` and has 74 packages including the root. The old
compiler package and the catalogue are absent.
