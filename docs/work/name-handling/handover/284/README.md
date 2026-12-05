# Item 284: the `tcl-optimiser` crate

**STATUS_LINE** Started 5 December 2026 from `b22f650b07` (`origin/work`, item 283 completed). The design is [step 12 of the compiler split](../../../../design/compiler/crate-split/12-diagnostics-optimiser.md) (step 12b); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md). Item 643 (`elimination.rs` over the 2,000-line limit) is folded in. Item 257 (`tcl-diagnostics`, step 12a) ran at the same time in another session; the two met in the shared ledgers and in the analyser references the optimiser used to make. Related handovers: [256](../256/README.md), [283](../283/README.md), [255](../255/README.md).

Done when (plan): `rust/tcl-optimiser` builds, `tcl-spec-hooks`, `tcl-engine-tclvm`, `tcl-spectcl` and the CLI name it rather than `tcl_compiler::optimiser`, and the step's measurement record (item 90) is filled.

## As built

Commits `5706d21654` (the move), `955ba901d2` (consumers and the `elimination.rs` split), `abaad22b8e` and `3e89705908` (gates, ledgers, host lockfiles), `2ee84cee0e`, `fa10e69515` and the branch-folding fixture commit (clippy and a test fixture), with merges of `origin/work` between them, and the close-out commit (`git log --grep "item 284"`).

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

EVIDENCE

## Departures from the design

1. **`tcl-compiler` stands in for `tcl-unit`.** The design puts the crate above `tcl-unit`, which item 258 builds; item NEWITEM swaps the edge.
2. **The elimination scans stay in the unit crate** as `tcl_compiler::source_reads`, rather than splitting between the unit and `tcl-analysis`: every scan reads a `FunctionUnit` or the unit's module, which are `tcl-unit`'s.
3. **`increment_rewrite` and `read_schedule` moved with the optimiser**, their only user, as `module-layers` already ranked them.
4. **`original_body_optimiser_report` takes the registry and dialect** as arguments, as the capsule method did, rather than `optimiser_report(&capsule)` alone.

## Leftovers

LEFTOVERS
