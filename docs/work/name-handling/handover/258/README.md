# Item 258 — extract `tcl-unit`

[Plan](../../plan.md) · [Step 13 design](../../../../design/compiler/crate-split/13-unit-and-db.md)

The former `tcl-compiler` crate is now `tcl-unit`. It owns the unit build,
whole-unit passes, retained-source queries and `ssa_source_view` (item 613).
The `api` module exposes the unit records and build options. Consumers use
`tcl-expr`, `tcl-syntax` and `tcl-native-model` directly for the former façade
exports. Sixteen direct edges had no remaining source reference and were
removed. No visibility was widened for tests.

The package rename and the edge swaps in 660–662 must land together because
Cargo resolves all workspace manifests before compiling. The original source
and its oracles remain usable under the new package path.

The iRules rule migration remains item 285. Connection scope still supplies
typed event-cell facts to the unit builder. The broader handle lifetime model
belongs to item 391. No changes were made to either rule or scope semantics.

The targeted check, host lockfile resolution and CI path checks passed.
`module-layers --check` reports 27 modules and zero back-edges. The crate
layer gate generated 325 bans, and `cargo deny check bans` passes with the
new wrappers. The owner manifest and documentation link check pass.
Workspace Clippy, the full gate batch, bytecode comparison, rebuild
measurements and five integration suites remain open.
