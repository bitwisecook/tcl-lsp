# Item 659 — verify the codegen dependency cut

[Plan](../../plan.md) · [Item 292 design](../../../../design/build-time/292-codegen.md)

At the first checkpoint, `cargo tree -p tcl-codegen -e normal` included
`tcl-unit` and excluded `tcl-diagnostics` and `tcl-optimiser`.
`compile_wasm` and its backend took `CompilationUnit` directly to
preserve retained source and per-function facts during emission. The native
plan also read the unit to build its AOT proofs. Item 50 still owns the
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
tree and both crates to avoid rebuilding after the edit. At that checkpoint both stronger conditions were open. The
[codegen design's verification section](../../../../design/build-time/292-codegen.md#verification)
allowed the driver test rebuild.

The follow-up narrows the driver integration test's shared fixture to
`wasm_link.rs`. The fixture's other analyser helpers had kept the dev edge
alive. `cargo tree --locked -p tcl-compile -e normal,dev` now excludes
`tcl-diagnostics`, and the normal codegen tree still shows both paths to
`tcl-unit`. In `cargo test --locked -p tcl-diagnostics -p tcl-codegen -p
tcl-compile --no-run`, the warm no-edit control took 0.39 s and rebuilt zero
units. The same one-line analyser edit took 84.98 s and rebuilt only the
`tcl-diagnostics` library and its test harness. This run used four build
jobs and the non-incremental test profile at optimisation level 1. Item
292's third line passes. Its first line remains open.

Item 292 subsequently moved both unit reads behind the retained analysis
interface in `tcl-analysis`. The normal emitter dependency tree now
excludes `tcl-unit`, `tcl-diagnostics` and `tcl-optimiser`. The repeated
warm analyser edit took 6.443 s and rebuilt only `tcl-diagnostics`.
Item 292's first and third checks both pass. See the
[item 292 handover](../292/README.md) for the full check results.
