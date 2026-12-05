# Item 659 — verify the codegen dependency cut

[Plan](../../plan.md) · [Item 292 design](../../../../design/build-time/292-codegen.md)

`cargo tree -p tcl-codegen -e normal` includes `tcl-unit` and excludes
`tcl-diagnostics` and `tcl-optimiser`. Item 292's first done-when line still
fails. `compile_wasm` and its backend take `CompilationUnit` directly to
preserve retained source and per-function facts during emission. The native
plan also reads the unit to build its AOT proofs. Item 50 still owns the
annotated-command migration (48 files in `tcl-codegen/src` name
`tcl_binding`).

Item 259's analyser edit appends `const _: u32 = 1;` to
`tcl-diagnostics/src/analyser/diagnostics/widget_command.rs`. With a warm
`cargo test -p tcl-diagnostics -p tcl-codegen -p tcl-compile --no-run`, the
edit rebuilt `tcl-diagnostics` and `tcl-compile` in 5.71 s. The driver tests
include shared WASM helpers that name diagnostic types, so the driver's
dev-dependency is still in that selection. Cargo rebuilt zero codegen units.

Item 659 permits the documented unit dependency and requires no codegen
rebuild. Item 292's plan still requires the unit to be out of the normal
tree and both crates to avoid rebuilding after the edit. Both of those
stronger conditions remain open. The [codegen design's verification
section](../../../../design/build-time/292-codegen.md#verification) already
allows the driver test rebuild.

The follow-up narrows the driver integration test's shared fixture to
`wasm_link.rs`. The fixture's other analyser helpers had kept the dev edge
alive. `cargo tree --locked -p tcl-compile -e normal,dev` now excludes
`tcl-diagnostics`, and the normal codegen tree still shows both paths to
`tcl-unit`. A fresh warm rebuild is required to close item 292's third line.
