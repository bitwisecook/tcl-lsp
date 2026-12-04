# Item 255: the `tcl-analysis` crate

**[completed]** 4 December 2026. Started 4 December 2026 from `77675de4df` (`origin/work`, item 254 completed). The design is [step 10 of the compiler split](../../../../design/compiler/crate-split/10-tcl-analysis.md); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md). Related handovers: [254](../254/README.md), [253](../253/README.md).

Done when (plan): `rust/tcl-analysis` builds, `value-transfers` and `registry-axes` name its roots, and the step's measurement record (item 90) is filled.

## As built

Commits `fc517f7d5e`, `f8166c50d5` and `e7e7f30310` (the back-edges, before the move), `a3f866a8f0` (the move and the consumer rewrite), `738d4dd731` (crate layers, `deny.toml`, layering owners, gate roots, ledgers, host lockfiles) and the close-out commit (`git log --grep "item 255"`). The three `wip 255` commits were pushed without the session trailers; they cannot be reworded without a force-push.

- **What moved into `rust/tcl-analysis`** (106 files, about 46.6k lines, as they were apart from paths, visibility and doc comments on widened items): `sccp`, `value_transfer`, `type_infer`, `intervals`, `interval_bounds`, `static_loops`, `side_effects`, `value_shapes`, `dataflow_graph`, `condition_facts`, `expression_rewrite`, `scan_predicate`, `executable_ir`, `world_state_ssa`, `dispatch_proof` and `semantic_analysis`, with three modules made in this step from code that was elsewhere: `procedure_summaries`, `scope_aliases` and `trace_facts`. No `tcl_expr_eval` was left to move (item 280). Taint, interprocedural, shimmer, GVN and escape stay in the compiler for `tcl-unit` (item 258).
- **Back-edges cleared** (`module-layers` before: `tcl-analysis` 50 references in 11 pairs, report 74 modules and 93 references in 24 pairs; after: `tcl-analysis` has no back-edges, report 50 modules and 43 references in 13 pairs):
  - `value_transfer::queries::proven_values` and `value_transfer::original_diagnostic_values` read a built unit. They are the compiler's `value_queries` module (ranked `tcl-unit`); `written_before` stays in `value_transfer::queries`, which `value_queries` reads.
  - `TypePropagationMetadata::for_function` is the method `FunctionUnit::type_propagation_metadata` (`compilation_unit/function_queries.rs`). `infer_function_return_type` and `infer_function_return_type_with_results` stay in `type_infer` and take the metadata as an argument.
  - `shimmer::hints::is_pure_intrep` and its constant string forms are `tcl_values::lattice::{is_pure_intrep, const_string_forms}`; `codegen_helpers::split_list_values` is `tcl_values::lists::split_list_values`.
  - `gvn::resolved_invocation_is_gvn_candidate` and `resolved_invocation_is_versioned_world_gvn_candidate` moved into `semantic_analysis`; `gvn` calls them there.
  - `side_effects` checks iRules with `DialectProfile::is_irules` directly; `taint::is_irules_dialect` did not move.
  - `types` (with `shimmer::type_name`, now `tcl_model::types::type_name`) and `semantic_optimisation` moved to `tcl-model`.
  - SCCP and value transfer read callee summaries through `procedure_summaries::ProcedureSummaries`. The trait has no lifetime parameter (one made `dyn ProcedureSummaries<'a>` invariant and broke the solver's borrows). Its three callback hooks (`apply_original_operation`, `apply_original_native_store`, `apply_original_native_value`) take `&mut dyn FnMut` visitors so the trait is object-safe; inherent `with_original_*` wrappers on `dyn ProcedureSummaries` keep the generic call shape. `ModuleProcedures` implements it in `interprocedural/transfer.rs` by delegating to its own methods. The data types it speaks (`ProcedureCall`, `OriginalSummaryScript`, `OriginalSummaryExpression`, `NativeValueRefusal`, `RerunSeeds`, `Rerun`, `PlaceAfter`, `RerunStance`, `CallTransfer`) moved with it.
  - `compilation_unit::ModuleTraceFacts` is `trace_facts::ModuleTraceFacts`; `optimiser::elimination`'s scope-alias scan (`scan_scope_aliases_with_metadata_context`, `statement_write_trace_targets`) is `scope_aliases`.
  - `mixed_region_plan` stays in the compiler, ranked `tcl-native-plan`. `semantic_analysis` mints its provenance token in `SemanticAnalysisBundle::guarded_intrinsic_provenance`; `mixed_plan` and `mixed_plan_with_optimisations` are the compiler's extension trait `mixed_region_plan::MixedPlans`, and `MixedRegionPlanAvailability` moved there.
- **Dependencies:** `tcl-lowering`, `tcl-binding`, `tcl-ir`, `tcl-model`, `tcl-values`, `tcl-source`, `tcl-names`, `tcl-expr`, `tcl-dialect`, `tcl-lexer`, `tcl-syntax` (`num-bigint`), `tcl-cmd-core`, `tcl-registry`, `tcl-native-model`, `tcl-core-types`, `tcl-runtime-api`, `rustc-hash`. No dev-dependencies, no edge to `tcl-catalogue`. A `test-support` feature (`tcl-ir/test-support`, `tcl-binding/test-support`) carries `executable_ir::evaluated_region_test_fixture`; `tcl-compiler/test-support` forwards to it, so `tcl-compiler-it` and `tcl-codegen(-it)` reach it without a new feature edge onto `tcl-analysis`.
- **Visibility.** 110 declarations were widened to `pub` (75 items, 33 fields, 2 modules: `value_transfer::argument_words` and `condition_facts`), plus the re-export lines that carry them, all because `tcl-compiler` or another consumer names them. None was widened for a test. Each carries a doc comment (`#![deny(missing_docs)]`); `implicit_hasher` is allowed on six functions the compiler calls with std-hashed maps. No `tcl_analysis::api` facade (item 628). The list, by file under `rust/tcl-analysis/src`:
  - `condition_facts.rs`: `ConditionReading`, `registry:`, `config:`, `policy:`, `trusted:`, `existence:`, `condition_read_guards`
  - `dispatch_proof.rs`: `analyse_original_dispatch_stability`, `analyse_reuse_dispatch_stability`
  - `expression_rewrite.rs`: `numeric_string_comparison_equivalence`
  - `intervals.rs`: `literal_int`
  - `procedure_summaries.rs`: `ProcedureCall`, `id:`, `procedure:`, `arguments:`, `literal_arguments`, `OriginalSummaryScript`, `new`, `OriginalSummaryExpression`, `parent:`, `base:`, `NativeValueRefusal`, `RerunSeeds`, `Rerun`, `result:`, `completes:`, `decided:`, `places:`, `PlaceAfter`, `existence:`, `value:`, `RerunStance`, `policy:`, `folds:`, `CallTransfer`, `OperationVisitor`, `ProcedureSummaries`
  - `sccp.rs`: `AnalysisBody`, `ModuleRun`, `analysis_body:`, `procedures:`, `owned:`, `level:`, `reads_exits:`, `ModuleLevel`, `NONE`, `reading`, `sccp_in_module`, `DiagnosticValueFacts`, `SolveInputs`, `extend_module_escaping`, `writes_any_variable_in`
  - `sccp/original_value_facts.rs`: `DiagnosticValueFacts`, `from_semantic`, `compatibility`, `values`, `executable_blocks`, `executable_edges`, `constant_branches`, `template_plans`, `retained_registry`, `matches_source_input`
  - `sccp/solver.rs`: `SolveInputs`, `cfg:`, `ssa:`, `param_constants:`, `policy:`, `extra_escaping:`, `trace:`, `folds:`, `module:`
  - `sccp/solver/frame_clobbers.rs`: `place_base`
  - `sccp/solver/statements.rs`: `prior_version`
  - `semantic_analysis.rs`: `matches_rebound_source`
  - `side_effects.rs`: `namespace_storage_scope_for_place`
  - `type_infer.rs`: `NormalProcedureResultTypes`, `types_in_force`, `infer_function_return_type`, `infer_function_return_type_with_results`
  - `type_infer/literals.rs`: `contents_type`
  - `value_transfer.rs`: `ArgWord`, `text:`, `source:`, `ExistenceStep`, `PRESERVE`, `of`, `apply`, `then`, `argument_words`, `decide_condition_detached`, `const_text`, `summary_steps`, `WordForm`
  - `value_transfer/argument_words.rs`: `call_arguments`, `OperandSource`
  - `value_transfer/expressions.rs`: `evaluate_expression_detached`, `evaluate_expression_in_module`, `decide_condition_detached`
  - `value_transfer/lattice_inputs.rs`: `const_to_exact`, `const_text`, `exact_to_lattice`
  - `value_transfer/procedure_calls.rs`: `summary_steps`
  - `value_transfer/queries.rs`: `written_before`
  - `value_transfer/queries/dict_bodies.rs`: `dict_body_operand_with_metadata_context`, `dict_body_with_metadata_context`, `DictBinder`
  - `value_transfer/queries/resolved_calls.rs`: `resolved_literal_semantics`, `resolved_iteration_plan`, `selected_iteration_plan`, `typed_incr_creates_absent`, `resolved_cell_update`, `resolved_body_absorbs_completion`
  - `value_transfer/queries/templates_and_selections.rs`: `WordForm`, `LiteralSelection`, `literal_selection`
- **Consumers** name `tcl_analysis::<module>` directly: `tcl-compiler` (223 files), `tcl-compiler-it` (58), `tcl-codegen` (13) and `tcl-codegen-it` (7), `tcl-explorer` (12), `tcl-lsp-db` and its `-it`, `bpf-tcl-ir` and its `-it`, `tcl-ide-views`. Ten manifests gained `tcl-analysis`. `tcl-cli`, `tcl-ide-assist`, `tcl-ide-model`, `tcl-lsp-it`, `tcl-dialect-tcl`, `tcl-registry` and `tcl-lowering` changed only paths or doc comments (`tcl_model::types`, `tcl_compiler::value_queries`), without a new edge.
- **Ledgers and gates.** `deny.toml` regenerated; `crate-roles.tsv` has `tcl-analysis	generic`; `crate-layers.tsv` puts it at layer 4a, rank 7, with `tcl-compiler` at rank 8; the layering owners list its allowed dependencies, and the analysis and grammar source scans and `LEGACY_PROTECTED` name it. `ANALYSIS_TIER_ROOTS` and the diagnostic-emission roots include `rust/tcl-analysis/src`, so `value-transfers` and `registry-axes` keep their pins on the moved files; `registry-axes`' `parse_literal_value` owner check scans both crates; the generated `registry-axes.md` and `value-transfers.md` are regenerated. `module-layers.tsv` drops the moved rows (`value_queries` is `tcl-unit`, `mixed_region_plan` `tcl-native-plan`) and `module-back-edges.tsv` lost 11 rows. `retired-api-gate` rejects `tcl_compiler::<module>` for the 16 moved modules, `types` and `semantic_optimisation`, and the moved item paths (`compilation_unit::ModuleTraceFacts`, `TypePropagationMetadata::for_function`, the scope-alias scan, the GVN predicates, `codegen_helpers::split_list_values`, `shimmer::hints::is_pure_intrep`, `shimmer::type_name`, `semantic_analysis::MixedRegionPlanAvailability` and the eight `value_transfer::` proven-value names), one-line `anywhere(..)` needles; the nine `tcl_compiler::side_effects::<item>` needles became the module needle. The owner-resolution manifest names `tcl-analysis` on its ten source-owner rows (`ConditionReading` now reads `pub`). The walker, memo and grammar ledgers follow the files. The name-resolution proof pages, the naming consumer matrix, the glossary, `project-layout.md` (new row), `current-architecture.md` and `type-tracking.md` name the new paths. `test-cleanup.tsv` lists the 48 candidate modules under `tcl-analysis`. The eight host lockfiles gained the package (additions only). Historical records (file-split plans, pause handovers, validation rosters, the `mathfunc-result-class-2131` evidence snapshot) keep the paths they were taken at.

## Tests

- Inline tests of moved files moved with them unchanged apart from paths: 216 `#[test]`s in `rust/tcl-analysis/src` (`cargo test -p tcl-analysis`: 218 passed with the doctests).
- One test moved between crates: `type_name_is_lowercase` from `tcl-compiler/src/shimmer/mod.rs` to `tcl-model/src/types.rs`, with the function. It calls only the public function.
- Item 499 deletions (2): `representation_plan.rs`' `guarded_plan_rejects_an_empty_runtime_guard_request` and `guarded_plan_carries_identity_and_canonical_domain_coverage`. Both built a `CommonAnalysisProvenance` by hand through a `#[cfg(test)]` minting helper in `semantic_analysis`, which cannot cross the crate boundary and which no production path has; the token is now minted only by `guarded_intrinsic_provenance`. The positive path stays covered through the public API by `tcl-compiler-it`'s `guarded_intrinsic_selection_requires_explicit_enablement` and `it_4::unit_p11::mixed_region_plan`.
- Path-only rewrites: 58 `tcl-compiler-it` files, 7 `tcl-codegen-it`, one each in `bpf-tcl-ir-it`, `tcl-lsp-db-it` and `tcl-lsp-it`, and the inline test modules. Three `value_transfer` test files in `tcl-compiler-it` read the proven-value queries through `tcl_compiler::value_queries::*`; `type_infer/source_metadata.rs` dropped an unused `use super::*`; `shimmer::hints`' tests import `ConstValue` themselves. Source-scan tests that read files by path now read `rust/tcl-analysis/src/...`. None changes an assertion.
- `retired_api_gate::tests::analysis_paths_cannot_return_to_the_compiler` (new) checks the needles; two fixture lines in the existing live-spelling lists now read `tcl_analysis::`.
- `cargo xtask test-cleanup --check` already fails at base. Twelve `tcl-analysis` modules count as grown (`dataflow_graph.rs::tests`, `dispatch_proof/tests.rs`, `executable_ir.rs`, four `sccp/original_value_facts/tests/*`, `sccp/tests/{assignment_folds, solver}.rs`, `side_effects/tests.rs`, `static_loops/original_simulation/tests.rs`, `value_shapes.rs::tests`): the heuristic counts a name as private when no `pub` declaration of it exists in the crate, and the smaller crate has fewer same-named `pub` twins. The test bodies are unchanged; as item 277 recorded for its growth, the ledger is left for item 499's pass.

## Evidence

- Done when: `rust/tcl-analysis` builds; `cargo tree -p tcl-analysis -e normal` has 67 crates (21 workspace crates) and no `tcl-compiler` or `tcl-catalogue`, with dev edges too. `value-transfers` and `registry-axes` scan `rust/tcl-analysis/src` through `ANALYSIS_TIER_ROOTS` and keep its pins (`scan_predicate.rs` 2). `cargo xtask module-layers`: before, `tcl-analysis` 50 references in 11 pairs; after, no back-edges (numbers above).
- GATES
- `cargo test -p xtask`: four failures, all present at the base `77675de4df` (run in a worktree there): `catalogue_callers::tests::the_allowlist_is_sorted_unique_and_explained` (item 614), the two `owner_resolution::source_internal::tests::source_routes_*` fixture tests and `util::test_sources::tests::a_hoisted_test_module_belongs_to_its_parent`.
- `cargo test -p tcl-compiler --lib` does not build alone, at base as at HEAD: two compiler unit tests (`optimiser/code_sinking.rs`, `analyser/state/full_analysis.rs`) call `tcl-binding` helpers gated on `test-support`. With `--features test-support`: 782 passed, 1 ignored. `tcl-model` 49 and `tcl-values` 99 pass.
- `-it` suites at HEAD (`26b0e1ca6e`; `RUST_MIN_STACK=67108864`, `TCL_LIBRARY` unset, `TCL_LSP_JIMSH` set), failures compared by test name against item 254's runs (`d2d5e06fc8`):

  | Suite | Item 254 | HEAD | HEAD-only | Fixed | Note |
  |---|---|---|---|---|---|
  | `tcl-compiler-it` | 1,579 | 1,579 | 0 | 0 | identical set |
  | `tcl-codegen-it` | 111 | 111 | 0 | 0 | identical set |
  | `tcl-vm-it` | 42 | 42 | 0 | 0 | identical set |
  | `tcl-lsp-it` | 1,380 | 1,380 | 0 | 0 | identical set |
  | `tcl-lsp-server-it` | 36 | 37 | 2 | 1 | see below |

  The server suite's HEAD-only names: `navigation_public::workspace_symbol_finds_a_symbol_in_an_unopened_indexed_file` ("workspace indexing did not publish scanned_only") passes alone at HEAD, twice; `preview_tickets_e2e::document_features::a_pack_declared_configuration_member_declares_no_method` fails alone too, and is the known upstream failure items 556 and 561 record (item 290's runs list it as well). The one fixed, `command_refinement_workspace_public::package_source_command_requires_an_inherited_package_edge`, is item 254's intermittent one. Item 290's commits (the LSP server, session, documents and navigation crates) landed between item 254's runs and this HEAD; this item changed no file in those crates. So no failure appears only because of this item.
- Bytecode: `tcl dis` from the `tcl` CLI built at HEAD (`26b0e1ca6e`) against item 254's outputs from its HEAD `d2d5e06fc8` (no compiler, codegen or registry change lies between it and this item's base), on item 253's 39 files (tcllib modules and Tcl's own library) for 8.4, 8.6, 9.0 and 9.1: 156 of 156 outputs identical (723 bytecode units).
- Measurement (item 90): after a one-line edit to `tcl-analysis/src/sccp/solver.rs`, `cargo test -p tcl-analysis --lib --no-run` recompiled 1 crate (`tcl-analysis`, 6.7 s), as the design expects; after an edit to `tcl-compiler/src/analyser/bounds_checks.rs` it recompiled none. 69 workspace crates depend on `tcl-analysis` (normal and dev edges); its normal cone is 67 crates. The release-latency, VM benchmark and peak-RSS measurements are CI-only and were not taken (as for items 252, 253, 254 and 279).

## Departures from the design

1. **`value_queries` is a compiler module, not `value_transfer::queries` moving whole.** Only `proven_values` and `original_diagnostic_values` read a built unit; the rest of `queries` is per-function and moved with `value_transfer`.
2. **`mixed_region_plan` stays in the compiler** (ranked `tcl-native-plan`), not in `tcl-analysis` as the design's table puts it: it names native-plan modules. `semantic_analysis` keeps the capability token (`CommonAnalysisProvenance`, private field) and hands it out through `guarded_intrinsic_provenance`; the plan methods are the extension trait `MixedPlans`. Two unit tests that minted the token by hand were deleted (above).
3. **The iRules check was inlined** (`DialectProfile::is_irules`) rather than moving `taint::is_irules_dialect` to `tcl-model`.
4. **`infer_function_return_type` stays in `type_infer`**; only `TypePropagationMetadata::for_function`, the part that read the unit, moved up (as `FunctionUnit::type_propagation_metadata`).
5. **`types`, `type_name` and `semantic_optimisation` went to `tcl-model`** in this step (steps 5 and 12 had planned them there); `split_list_values` is `tcl_values::lists`, `is_pure_intrep` `tcl_values::lattice`.
6. **New modules** `procedure_summaries`, `scope_aliases` and `trace_facts` hold what moved out of `interprocedural`, `optimiser::elimination` and `compilation_unit`. `ProcedureSummaries` has no lifetime parameter and uses `dyn FnMut` visitors; it still reads `ModuleProcedures`' records, not INT-e's product `ProcSummary`.
7. **No `tcl_analysis::api`.** The module tree is kept and items crossing the boundary are `pub` (110), as items 253 and 254 did; the hidden native items are step 11's.
8. **The `test-support` feature** is reached only through `tcl-compiler/test-support`.

## Leftovers

- **Item 628:** `tcl_analysis::api` and narrowing the 110 widened items.
- **Item 629:** move `tcl_compiler::value_queries` and `ModuleProcedures`' `ProcedureSummaries` implementation into `tcl-unit` with item 258, and `ProcedureSummaries` onto INT-e's `ProcSummary`.
- **Item 630:** move `mixed_region_plan` (and the `MixedPlans` extension trait) into `tcl-native-plan` with item 256.
- Item 499: the twelve `tcl-analysis` modules `test-cleanup` counts as grown (above).
- Items 556 and 561 (unchanged): the `preview_tickets_e2e` pack-declared member failures.
