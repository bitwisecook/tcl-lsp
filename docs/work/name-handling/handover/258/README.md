# Item 258 — extract `tcl-unit`

[Plan](../../plan.md) · [Step 13 design](../../../../design/compiler/crate-split/13-unit-and-db.md)

The former `tcl-compiler` crate is now `tcl-unit`. It owns the unit build,
whole-unit passes, retained-source queries and `ssa_source_view` (item 613).
The `api` module exposes the unit records and build options. Consumers use
`tcl-expr`, `tcl-syntax` and `tcl-native-model` directly for the former façade
exports. Sixteen unused direct dependencies were removed. Test-visible
entries retain their original visibility.

The package rename and the edge swaps in 660–662 must land together because
Cargo resolves all workspace manifests before compiling. The original source
and its oracles remain usable under the new package path.

The iRules rule migration remains item 285. Connection scope still supplies
typed event-cell facts to the unit builder. The broader handle lifetime model
belongs to item 391. No changes were made to either rule or scope semantics.

The targeted check, host lockfile resolution and CI path checks passed.
`module-layers --check` reports 27 modules and zero back-edges. The crate
layer gate generated 325 bans, and `cargo deny check bans` passes with the
new wrappers. `make xtask-gates` passed all 50 gates.

The reference shells are Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, plus
Jim `0.84-15-g2f8e155`. The pre-change CLI was built at `4aaab76de`.
It reproduced all 156 archived item 283 disassemblies on Tcl 8.4, 8.6, 9.0
and 9.1. The post-extraction bytecode and five integration-suite comparisons
remain open. `cargo clippy --workspace --all-targets -- -D warnings`
passes after the merge. The merged lowering code keeps the same CFG
enrichment and clobber index with the lint fixes applied.

The [rebuild measurements](../../../build-test-cost/current-state.md#unit-extraction-items-258-660662)
cover the diagnostics, native-plan and optimiser edges. The module check
still reports zero back-edges after merging `f840fe3ba`. That merge also
brought in the archived bytecode baseline and two test binaries, which now
have shard assignments. The locked metadata check covers 373 test targets.
