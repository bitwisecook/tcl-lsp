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
and 9.1. The extracted CLI at `8518786d4` reproduced all 156 as well, using
the recovered 39-file corpus. `cargo clippy --workspace --all-targets -- -D warnings` passed on
the merged source with the lowering lint fixes (664) and retired qualifier
deduplication (665). The exact seeded test and all 22 retired-API tests
passed.

After the clock and grammar merge, the CLI build matched 155 of
the 156 disassemblies. The difference was the Tcl 8.4 output for Tcl 9.0.4's
`library/readfile.tcl`, which calls `tcl::prefix`. The merge includes
`e93d2e60f`, which removes the Tcl 8.4 and 8.5 prefix ensemble registration.
`info commands ::tcl::prefix` returned no command in the reference Tcl 8.4
and 8.5 shells and one command in the 8.6, 9.0 and 9.1 shells.
The subsequent VM conformance merge at `18139a32f` reproduced the same
156 outputs, including that one difference from item 283.

The [rebuild measurements](../../../build-test-cost/current-state.md#unit-extraction-items-258-660662)
cover the diagnostics, native-plan and optimiser edges. The module check
still reports zero back-edges after merging `f840fe3ba`. That merge also
brought in the archived bytecode baseline and two test binaries, which now
have shard assignments. The locked metadata check covers 374 test targets
after the merge that added the per-release script library test.

The drift rerun before the native-host merge passed 48 of 50. Its two ledger
failures came from the merged scan changes. The focused rerun passed both
`crate-layer` and `memo-type` after recording the new memo sites and the
additional database test observation. The later `make xtask-gates` passed
all 50 gates. `make prep-pr` is pending after the workspace reached its disk
limit during the reruns. The integration suites are split into batches to
limit the number of test binaries held in the shared target at once.

| Suite | Item 283 named failures | Current named failures |
|---|---:|---:|
| `tcl-compiler-it` | 1,577 | 1,576 |
| `tcl-codegen-it` | 111 | 111 |
| `tcl-vm-it` | 42 | 43 |
| `tcl-lsp-it` | 1,380 | 1,380 |
| `tcl-lsp-server-it` | 37 | 76 before the open-document source-view fix |

The compiler run completed all 14 test binaries, codegen completed all seven,
and the LSP run completed all eight. These results precede the merge of the
per-release VM script libraries. Item 283's named failure lists were held in
its session scratchpad. The differences are confirmed by count. Both inliner
containment tests pass.
The initial codegen run reported 114 failures. With a writable Wasmtime
cache, three checks passed that previously failed while creating the cache.
The other failure names were identical across the two runs.
The initial VM run hit the old generated coroutine fixture's stale Cargo
dependencies. After switching that fixture to the VM's public compile and
evaluation path with the Tcl core surface, its isolated WASM test passed.
The full VM rerun changed only that test's outcome, from failure to pass.
The plain LSP suite count includes 808 conformance rows that stopped on the
missing `TCL_LSP_TCLVM` setting. `cargo xtask conformance` builds that binary
and the runtime `run_script` example and supplies both to the harness.

The first server run completed 45 harnesses after the per-release VM library
merge. Of 76 failures, three passed in isolation and 73 reproduced. The
additional preview-ticket check also failed alone. The merged scan-budget
change deferred standalone roots with no source edges, including open
documents whose editor requests require a settled view. The fix admits open
documents to root discovery and keeps closed-file capture bounded by the
source graph.

With that fix, `navigation_public` went from 21 failures to eight and
`preview_tickets_e2e` from 16 to nine. Twenty-two previously failing cases
passed. The workspace-symbol cap test timed out while the drift-gate build
was running, and the known preview-ticket configuration case failed in the
grouped run. The workspace-symbol test passed alone in 45.31 seconds. The
preview-ticket case still failed alone, as it had before the fix.
All 50 `make xtask-gates` checks passed after the per-release library merge
and the open-document source-view fix. The exact workspace Clippy command
also passed on that revision.

The subsequent clock merge added a lint in the VM trampoline and four
drift failures. The trampoline now binds the procedure-entry result before
matching it. The clock tests use the shared Tcl list parser, and the scan
format oracles sit in a smaller test module. Both generated ledgers were
refreshed. All four focused drift checks and all 43 clock tests passed.
The full reruns passed all 50 drift gates and strict workspace Clippy.
All 50 drift gates also passed after `18139a32f` merged the VM's channel,
clock and procedure-entry changes.

The item 258 acceptance checks pass on the resumed detached worktree. The
module ledger reports zero back-edges and zero known dev-edges, `cargo deny
check bans` reports `bans ok`, and all 39 workspace manifests that depend
on `tcl-unit` name it in Rust source. The unit root exposes only its own
records through `api`; the remaining internal re-exports name unit modules.
The earlier bytecode difference and integration baseline remain recorded
above.

At `b7d5b917d`, strict workspace Clippy passed in 8m 41s. The checked-out
`xtask` batch list also passed all 50 gates using the executable built from
the unchanged Rust sources at the published checkpoint. The four-dialect
bytecode comparison reproduced the single archived Tcl 8.4 difference.

The CLI rebuilt with the database move matches all 156 disassemblies captured
from `18139a32f`. The item 283 archive still matches 155 of 156 outputs.
The sole difference is the Tcl 8.4 `readfile.tcl` case described above.

Before the item 285 merge, the workspace test build ran the suites with two
libtest threads. The compiler reported 1,576 failures. Its sorted test-name
hash matches the [item 285 replay](../285/README.md#checks). The one missing
baseline failure was the `switch_empty_arm_stages_analyse_in_linear_time`
timing assertion, which passed. Codegen reported 111, matching item 283.
LSP reported all 1,380 baseline failures by name. Its run used the same
unset `TCL_LSP_TCLVM` setting as item 283.

The server reported 41 failures across its complete set of test targets.
Each failure ran separately. Five passed, leaving 36 reproducible failures
against the timing-sensitive item 283 count of 37. The VM replay was still
running when the next merge began.

The combined database and item 285 tree passed strict workspace Clippy and
all 50 `xtask` gates. `make rust-check` also passed, including the standalone
runtime and WASM command-backing checks. The merged CLI reproduced all 156
disassemblies from `18139a32f`, with the same single Tcl 8.4 difference from
the item 283 archive.

The detached merge passed `make prep-pr`. The targeted Cargo tier passed all
31 smoke tests across 15 harness runs. The verified tree was pushed to `work`
at `a716ec39e`.

The integration replay of `a716ec39e` exposed a live widget registration
regression in the Clippy cleanup. The lint fix had also inverted the guard
that refuses registration when a live instance already occupies the slot.
`24003b314` restores that guard. All seven affected LSP tests and nine
compiler tests passed individually. `make rust-check` passed on the corrected
tree with all 50 drift gates, and the corrected CLI still matches all 156
disassemblies from `18139a32f`.

## Final integration comparison

The corrected source at `814dc3679` passed `make rust-check` and `make prep-pr`.
The latter passed all 31 Rust smoke tests across 15 harness runs. The detached
tree was pushed to `work` after fetching and merging its current head.

The replay used Cargo-built test binaries with two libtest threads and the
same interpreter settings recorded above. The two VM-on-WASM coroutine
cases ran individually and both passed. Counts below are failures.

| Suite | Item 283 | Corrected replay |
|---|---:|---:|
| `tcl-compiler-it` | 1,577 | 1,576 |
| `tcl-codegen-it` | 111 | 111 |
| `tcl-vm-it` | 42 | 43 |
| `tcl-lsp-it` | 1,380 | 1,380 |
| `tcl-lsp-server-it` | 37 | 43 grouped, 37 after reruns |

The compiler failset matches the [item 285 replay](../285/README.md#checks).
The one missing baseline failure was the ten-second
`switch_empty_arm_stages_analyse_in_linear_time` assertion, which passed.
Codegen matches the earlier replay by test name. The native VM failset has
all 43 failing names from the earlier detached replay. Its older baseline
of 42 is still unmatched. LSP reproduced all 1,380 baseline failure names
with the same unset `TCL_LSP_TCLVM` setting as item 283.

The server replay completed 45 harnesses. The server test crate used a local
unoptimised test override to fit the workspace build. Five of the 43 grouped
failures passed in a run on their own. Two remaining failures had passed in
the earlier comparison. Both returned an empty initial `workspace/symbol`
response before any rename. They are the existing plan items 568 and 593.
Three more isolated runs of each case made 568 pass once and fail twice.
Item 593 failed in all three. With the cases that passed on rerun accounted
for, 37 failures remained. Item 283 records the server count, so the
comparison here is by count.
