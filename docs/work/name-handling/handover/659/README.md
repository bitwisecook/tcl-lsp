# Item 659 — verify the codegen dependency cut

[Plan](../../plan.md) · [Item 292 design](../../../../design/build-time/292-codegen.md)

`cargo tree -p tcl-codegen -e normal` includes `tcl-unit` and excludes
`tcl-diagnostics` and `tcl-optimiser`. Item 292's first done-when line still
fails. `compile_wasm` and its backend take `CompilationUnit` directly to
preserve retained source and per-function facts during emission. The native
plan also reads the unit to build its AOT proofs. Item 50 still owns the
annotated-command migration (48 files in `tcl-codegen/src` name
`tcl_binding`).
