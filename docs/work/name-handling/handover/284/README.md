# Item 284: the `tcl-optimiser` crate

**[completed]** 5 December 2026. Started 5 December 2026 from `b22f650b07` (`origin/work`, item 283 completed). The design is [step 12 of the compiler split](../../../../design/compiler/crate-split/12-diagnostics-optimiser.md) (step 12b); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md). Item 643 (`elimination.rs` over the 2,000-line limit) is folded in. Item 257 (`tcl-diagnostics`, step 12a) ran at the same time in another session; the two met in the shared ledgers and in the analyser references the optimiser used to make. Related handovers: [256](../256/README.md), [283](../283/README.md), [255](../255/README.md).

Done when (plan): `rust/tcl-optimiser` builds, `tcl-spec-hooks`, `tcl-engine-tclvm`, `tcl-spectcl` and the CLI name it rather than `tcl_compiler::optimiser`, and the step's measurement record (item 90) is filled.

## As built

Commits `5706d21654` (the move), `955ba901d2` (consumers and the `elimination.rs` split), `abaad22b8e` and `3e89705908` (gates, ledgers, host lockfiles), `2ee84cee0e`, `fa10e69515` and `b7fdf56e0c` (clippy and the branch-folding fixture), with merges of `origin/work` between them, and the close-out commit (`git log --grep "item 284"`).

- **What moved into `rust/tcl-optimiser`** (52 files, about 24.1k lines): the whole of `tcl-compiler/src/optimiser` (its `mod.rs` is the crate's `lib.rs`), plus `increment_rewrite` and `read_schedule`, which only the optimiser used (`module-layers` already ranked them `tcl-optimiser`). Code moved as it was apart from paths: `crate::optimiser::` is `crate::`, `crate::expr_ast`/`expr_parser`/`naming` name `tcl_expr`/`tcl_syntax` directly, and every other `crate::` path names `tcl_compiler::`. `read_schedule` keeps its `pub(crate)` items.
- **What stayed below, and where.** The design's calls from the lower modules into the optimiser:
  - `method_barrier` (read by `unit_scope`) is `tcl_compiler::method_barrier`, as the design's `tcl-unit` module.
  - The elimination scans (`elimination/source_reads.rs`: the textual and read-modify-write hidden reads, the global alias and traced-global scans, `OriginalReadFootprint`), which SCCP's caller, shimmer and the analyser read, are `tcl_compiler::source_reads`.
  - `eq_ne_compares_as_strings` and the literal-number classifiers it shares with the optimiser's `numeric_proofs` (`is_integer_string`, `is_numeric_string_in_every_release`, `is_nan_string_in_any_release`, `fixed_operand_text` and the rest) are `tcl_analysis::literal_numbers`; the analyser reads the first, the optimiser all of them.
  - `optimiser_report(&capsule)` is `tcl_optimiser::original_body_optimiser_report(&capsule, registry, dialect)`. `BodyAnalysisCapsule::original_body_optimiser_report` and the uncalled `original_body_optimisations` are gone; `tcl-lsp-db` calls the free function.
  - `MAX_OPTIMISER_WALK_DEPTH` was already `tcl_source::limits`; `semantic_optimisation` was already `tcl_model`.
- **No analyser edge.** Item 257 moved `writes_externally_read_special_variable` onto `FunctionUnit` and `document_declared_surface` to `tcl_binding::stubs`, the design's two source facts, so the optimiser names nothing in the analyser and `tcl-optimiser` does not depend on `tcl-diagnostics`. `cargo tree -p tcl-optimiser -e normal` has 74 crates (24 workspace crates), and neither `tcl-diagnostics` nor `tcl-catalogue`.
- **The crate sits above `tcl-compiler`.** The passes read `compilation_unit`, `interprocedural`, `gvn`, `taint`, `unit_scope` and the rest of what item 258 calls `tcl-unit`, so `tcl-optimiser` depends on `tcl-compiler` as a stand-in for `tcl-unit` (layer 4a, rank 9), as `tcl-native-plan` does (item 660). Dependencies: `tcl-compiler`, `tcl-analysis`, `tcl-lowering`, `tcl-binding`, `tcl-source`, `tcl-names`, `tcl-values`, `tcl-model`, `tcl-expr`, `tcl-dialect`, `tcl-lexer`, `tcl-syntax`, `tcl-cmd-core`, `tcl-registry`, `tcl-native-model`, `tcl-core-types`, `tcl-runtime-api`, `tcl-ir`. No features, no dev-dependencies.
- **`elimination.rs` split** (item 643). The dead-store half moved to `elimination/dead_stores.rs` (863 lines): `DeadStore`, dead-store elimination and the unused-assignment emitters, the aggressive dead-code fixpoint and its emitter, and `store_is_seen_elsewhere`. `elimination.rs` (1,164 lines) keeps the pass entry, unreachable blocks, the raise proofs and the source-purity scans; it re-exports `DeadStore` (public before) and uses the rest. The tests that read the dead-store helpers moved with them to `elimination/dead_stores/tests.rs`. `file-sizes --check` passes.
- **Visibility.** 38 `tcl-compiler` items widened to `pub` for the new crate (none for a test): `OriginalOptimiserPreparedUnit` and six of its methods, `original_optimiser_prepared_unit`, `prepare_raw_optimiser_interprocedural`, `OriginalOptimiserSourceOrigin::analysis_context`; `CompletionWalk`, its `for_module` and `word_in`, and a new `calls()` getter (the field stays crate-private); `ExitReading` and its four fields, `ExitBody`, `ExitBody::of`, `exit_value`; `ModuleProcedures` and `ModuleProcedures::of_unit`; `gvn::is_pure_tokens_with_metadata_context`; the `method_barrier` module, `MethodDispatchBarrier`, `allows_locals` and `compute`; the `source_reads` module, `OriginalReadFootprint`, `possible_names`, `original_hidden_reads` and the five scans. In `tcl-analysis` the `literal_numbers` module and its seven public functions are new public API. Each new public item has a doc comment (the crate denies missing docs) and `#[must_use]` where clippy asks. No `#[doc(hidden)]`.
- **Consumers** name `tcl_optimiser::` directly: `tcl-cli`, `tcl-cli-support`, `tcl-engine-tclvm`, `tcl-spectcl`, `tcl-explorer`, `tcl-lsp-db`, `tcl-lsp-server`, `tcl-lsp-session`, `tcl-lsp-commands`, `tcl-lsp-diagnostics`, `tcl-ide-diagnostics`, `tcl-ide-diagnostics-fixtures`, `tcl-ide-edit`, `tcl-mcp`, `xtask` and the `-it` crates (`tcl-compiler-it`, `tcl-codegen-it`, `tcl-lsp-it`, `tcl-lsp-db-it`, `tcl-spectcl-it`, `tcl-spec-hooks-it`): 21 crates gained the edge. `tcl-spec-hooks` itself never named the optimiser (its tests in `tcl-spec-hooks-it` do), and neither `tcl-compile` nor `tcl-codegen` does. No compatibility re-export.
- **Ledgers and gates.** `crate-layers.tsv` (`tcl-optimiser	4a	9	generic`) and `crate-roles.tsv`; `deny.toml` regenerated (`crate-layer --write`). The layering owners list the crate's allowed dependencies (`OPTIMISER_FOUNDATION_OWNERS`, with `tcl-compiler` as the stand-in) and `LEGACY_PROTECTED`; the analysis and grammar source scans, `ANALYSIS_TIER_ROOTS`, the hidden-API crate list and the `diag-emission` roots name it. `module-layers.tsv` drops the `optimiser`, `increment_rewrite` and `read_schedule` rows and gains `method_barrier` and `source_reads` (rank 9); the `body_analysis_capsule` → `optimiser` back-edge is gone (`module-back-edges.tsv`, step 1's open list). `retired-api-gate` rejects `tcl_compiler::optimiser`, `::increment_rewrite` and `::read_schedule` (one-line `anywhere(..)` needles). The owner-resolution manifest's optimiser rows name the `tcl-optimiser` package and its modules; `grammar-bypasses.tsv` follows `strip_literal_delims` to `tcl-analysis`; `registry-axes` and `value-transfers` are regenerated; four host lockfiles gained the package (additions only). `project-layout.md` has a `tcl-optimiser` row, and the `tcl-compiler` row names `method_barrier` and `source_reads` instead of the optimiser. The split-test, walker, parser-review and test-cleanup ledgers and the name-resolution proof pages follow the files. Historical records (file-split plans, handovers, validation rosters, build-time measurements) keep the paths they were taken at.

## Tests

- Inline tests moved with their files, unchanged apart from paths: `cargo test -p tcl-optimiser --lib` runs 165, all passing.
- Moved: the dead-store tests from `elimination/tests.rs` to `elimination/dead_stores/tests.rs`, next to the helpers they read.
- Rewritten fixtures (no assertion changed), so the crate needs no dev-feature edge onto another crate's `test-support`:
  - `branch_folding` tests built their unit through `CompilationUnit::from_branch_folding_fixture`, a `#[cfg(test)]` constructor in `tcl-compiler`. It is deleted; the tests build a standalone unit over an empty registry with the public constructor and set its source and top level.
  - `code_sinking` tests used `tcl-binding`'s test-support `native_call_for_test`; they have a local copy.
  - `unused_procs` tests used `tcl_compiler::interprocedural::test_body_identity::fixture_id`; they have a local helper.
- Path-only rewrites in the `-it` crates (44 `tcl-compiler-it`, 8 `tcl-lsp-it`, 5 `tcl-lsp-db-it`, 4 `tcl-codegen-it`, 4 `tcl-spectcl-it`, 2 `tcl-spec-hooks-it` files) and `rustfmt` reflows. None changes an assertion.
- New: `retired_api_gate::tests::optimiser_paths_cannot_return_to_the_compiler`.
- Deleted: `CompilationUnit::from_branch_folding_fixture` (a test constructor, not a test) and `BodyAnalysisCapsule::original_body_optimisations` (no caller). Item 499: no test touched here reads private state across the new crate boundary. The split-test survey's optimiser packages (G1–G3) stay proposals: no `-it` test moved into the new crate.

## Evidence

- Done when: `rust/tcl-optimiser` builds (`cargo test -p tcl-optimiser --lib`: 165 passed). `tcl-engine-tclvm`, `tcl-spectcl`, `tcl-cli` and `tcl-cli-support` name `tcl_optimiser::` and no `tcl_compiler::optimiser` path remains in the workspace (`retired-api-gate` holds that). `tcl-spec-hooks` never named the optimiser; its tests in `tcl-spec-hooks-it` name `tcl_optimiser::`. The measurement is below.
- Measurement (item 90): after a one-line edit to `tcl-optimiser/src/profiles.rs`, `cargo test -p tcl-optimiser --lib --no-run` recompiled 1 crate (3 min 55 s in the optimised test profile). `cargo tree -p tcl-diagnostics -e normal,dev` has no `tcl-optimiser` and `cargo tree -p tcl-optimiser -e normal` has no `tcl-diagnostics`, so an optimiser edit cannot rebuild the analyser crate, nor an analyser edit the optimiser. An edit inside `tcl-compiler` still rebuilds both until item 258 splits out `tcl-unit`. The release-latency measurements are CI-only and were not taken.
- Gates: `make xtask-gates` on the tree merged with `origin/work` at `ab2139e487` (item 257 closed out): 50 of 50, `file-sizes` (item 643) included. Earlier runs on this branch failed gates on item 257's in-flight move (`owner-resolution`, `retired-api-gate`, `grammar-bypass`, `registry-axes`, `kcs-index-links`); 257 fixed them upstream. `make check-host-lockfiles` passes.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean for this item's code after `2ee84cee0e` and `fa10e69515`. It also stopped on item 257's code (`must_use` and `implicit_hasher` on items it widened, two `too_many_lines`, an `assert_is_empty` and an `arc_with_non_send_sync` in tests); with those annotated locally (not committed) every target is clean.
- `cargo test -p xtask`: five failures, the four known ones and `registry_axes::tests::every_file_is_clean_or_at_its_pin` (item 257's `var_command.rs` pin). `cargo test -p tcl-analysis`: passes. `cargo xtask module-layers`: OK; 26 modules, 0 back-edge references (the `body_analysis_capsule` → `optimiser` edge is gone).
- `-it` suites (`RUST_MIN_STACK=67108864`, `TCL_LIBRARY` unset, `TCL_LSP_JIMSH` set): `tcl-compiler-it` fails the same 1,577 tests by name as item 283's run, with none new and none fixed. The coordinator parked the effort while disk was short, so `tcl-codegen-it`, `tcl-vm-it`, `tcl-lsp-it` and `tcl-lsp-server-it` were not rerun, and the `tcl dis` and CLI optimise-output comparisons were not taken (the item-283 baselines are kept in the session scratchpad only). The optimiser's code moved unchanged apart from paths, and `tcl-compiler-it` holds most of the optimiser's integration tests.
- The suites shared one target directory with item 257's concurrent session. Source files that differed between the checkouts were touched before each run so cargo rebuilt them from this checkout.

## Departures from the design

1. **`tcl-compiler` stands in for `tcl-unit`.** The design puts the crate above `tcl-unit`, which item 258 builds; item 662 swaps the edge.
2. **The elimination scans stay in the unit crate** as `tcl_compiler::source_reads`, rather than splitting between the unit and `tcl-analysis`: every scan reads a `FunctionUnit` or the unit's module, which are `tcl-unit`'s.
3. **`increment_rewrite` and `read_schedule` moved with the optimiser**, their only user, as `module-layers` already ranked them.
4. **`original_body_optimiser_report` takes the registry and dialect** as arguments, as the capsule method did, rather than `optimiser_report(&capsule)` alone.

## Leftovers

- **Item 662:** swap `tcl-optimiser`'s `tcl-compiler` edge for `tcl-unit` when item 258 builds it, drop `tcl-compiler` from `OPTIMISER_FOUNDATION_OWNERS`, and re-measure an edit inside the unit crate.
- The four integration failsets and the full historical output comparisons are pending. See the rerun below.
- Item 257's session: the clippy findings above, if its close-out has not fixed them.

## Comparison inputs

The corpora, scripts and item 283 baseline outputs for the `dis`, diagnostic and optimise comparisons are in [crate-split-comparisons](../crate-split-comparisons/README.md).

## Parked-check rerun

On 5 December 2026 the rerun compared the item 283 CLI (`b22f650b07`)
with `work` as fetched at `4aaab76deb`. The branch advanced to include item
258 while the checks ran. The bytecode, Clippy and xtask results are for the
earlier checkout. A fresh CLI build at `0250cdd1`, after item 258, reproduced
item 663 on the original input in all three dialect selections and on the
reduced fixture under Tcl 9.0.
The runs used Rust 1.100.1, a shared target directory, four Cargo build jobs,
test-profile incremental compilation disabled, and `RUST_MIN_STACK=67108864`
for the output comparisons.

- **CLI diagnostics.** Stopped on the missing `T100` at line 14, column 17
  of Tcl 9.0.4's `library/foreachline.tcl`. The archived item 283 output
  includes `T100` and `W103`. The rerun retained `W103` and lost `T100`
  with auto dialect and with explicit Tcl 8.4 and 9.0. See the reduced
  [item 663 fixture](../663/open-path.tcl).
- **Bytecode.** All 156 `tcl dis` outputs matched on a reconstructed
  39-file selection across Tcl 8.4, 8.6, 9.0 and 9.1. The recovered
  historical manifest differs, so its full comparison is pending.
- **Clippy.** `cargo clippy --workspace --all-targets -- -D warnings`
  stopped with 18 findings in `tcl-compiler`, including
  `must_use_candidate` and `implicit_hasher` on public APIs.
- **xtask.** `cargo test -p xtask` gave 462 passes and the same four known
  failures. `registry_axes::tests::every_file_is_clean_or_at_its_pin` passed.
- **Pending after the stop.** The full 185-file diagnostic comparison, the
  historical bytecode and CLI optimise comparisons, LSP optimise output,
  the four integration failsets and the isolated server test. The original
  CLI inputs and archived item 283 outputs are available in
  [crate-split-comparisons](../crate-split-comparisons/README.md).

## Recovered-corpus verification

A fresh CLI built from `0250cdd1` was used for the recovered-corpus checks
on `991a005f`, which differs only in the verification notes. The commands
used the recovered manifests and the output archive from item 283
(`b22f650b07`). Both checkout prefixes were normalised to repo-relative
paths because the Tcl source folders were symlinked into the worktree.

| Check | Result at `991a005f` |
|---|---|
| `tcl dis` | 156 of 156 outputs match. All 39 original files were checked under Tcl 8.4, 8.6, 9.0 and 9.1. |
| CLI diagnostics | 256 of 263 outputs match (185 files). Seven outputs on five files lose nine `T100` and four `T101` warnings. |
| CLI optimise | 156 of 156 outputs match, using the original 39 files and four dialects. |
| Workspace Clippy | Exit 101. Three findings in `tcl-lowering` stop the build. See item 664. |
| `cargo test -p xtask` | 461 passed and five failed. The four known tests still fail. The new `retired_api_gate::tests::seeded_violations_are_flagged` failure reproduces alone. The `registry_axes` pin test passes. See item 665. |

The diagnostic deltas are all taint warnings. `foreachline.tcl` loses
`T100` in all three selections. `proc_arg_traits_examples.tcl` loses
three `T100` warnings on helpers with no call in the file.
The two `25-extract-variable` screenshot fixtures each lose one `T101`
on an uncalled procedure. These cases extend item 663's coverage.
`11_minifier_demo.tcl` loses three `T100` and two `T101` warnings on
paths fed by its in-file literal list, the clean-argument case in item 610.
The other diagnostic rows match.

LSP optimise output and the four integration failsets, including the
isolated LSP server test, remain pending after the gate regression.
