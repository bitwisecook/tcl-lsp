# Item 253: the `tcl-binding` crate (with item 583)

**[completed]** 4 December 2026. Started 4 December 2026 from `fbbc5877b6` (`origin/work`, item 279 completed). The design is [step 8 of the compiler split](../../../../design/compiler/crate-split/08-tcl-binding.md); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md). Item 583 (retire item 279's old-path re-exports) was folded in. Related handovers: [279](../279/README.md), [252](../252/README.md), [250](../250/README.md).

Done when (plan): `rust/tcl-binding` builds, its back-edge rows read 0, `walker-ownership` and `owner-resolution` name its paths, the shared-utility contracts name it as owner crate where `command_binding` was, and the step's measurement record (item 90) is filled. Item 583: callers name the owners' paths, the re-exports are deleted, and `retired-api-gate` rejects the old spellings.

## As built

Commits `401486d7b9` (the move and the consumer rewrite), `3a73f20cc4` (crate layers, `deny.toml`, layering owners, host lockfiles), `f63fddf9d5` (ledgers, gates and docs), `ab91698676` (gate file size, clippy), `d0838a1e7e` (project layout, test-cleanup) and the close-out commit (`git log --grep "item 253"`).

- **What moved into `rust/tcl-binding`** (548 files, as they were apart from paths and visibility): `command_binding`, `registry_invocation`, `realm`, `raw_binding`, `variable_bindings`, `var_resolve`, `signature_scan`, `dynamic_names`, `ir_helpers`, `word_subst`, the small modules that name binding back (`native_numeric`, `place_bridge`, `math_function_binding`, `existence_query`, `allocated_instance`, `array_destruction`, `lambda_literal`, `literal_contents`, `dictionary_bindings`, `script_binds`, `captured_cell`, `var_refs`) and six more the move needed (`execution_region`, `native_compilation_admission`, `site_claims`, `var_scoping`, `declared_frame_effects`, and `contents_source` as a private module). The analyser's declaration records (`ProcDef`, `ClassDef`, `MethodDef`, `ObjectMethodDef`, `DefinedSymbol`, the logical and original source declaration records) moved with them as `tcl_binding::declarations`, because binding's signature scan and source-structure queries issue them; their `AnalysisResult` impls stay in the analyser. `environment_ingress`, `analysis_control` and `alias` went to `tcl-model`.
- **Dependencies:** `tcl-source`, `tcl-names`, `tcl-values`, `tcl-model`, `tcl-ir`, `tcl-expr`, `tcl-dialect`, `tcl-lexer`, `tcl-syntax`, `tcl-cmd-core`, `tcl-regex`, `tcl-registry`, `tcl-native-model`, `tcl-core-types`, `tcl-runtime-api`. No dev-dependency on a crate above it; no edge to `tcl-catalogue`. Its `test-support` feature forwards to `tcl-ir/test-support` and is enabled only by `tcl-compiler`'s `test-support`, as `tcl-ir`'s is.
- **Visibility.** Items that cross the new boundary were widened from `pub(crate)` to `pub` (about 1,290 declarations); nothing was widened for a test. Test-only trace helpers the compiler's unit tests reached across the boundary were dropped rather than widened.
- **Consumers** name `tcl_binding::<module>` directly: 557 files in `tcl-compiler`, 528 in `tcl-compiler-it`, 66 in `tcl-codegen`, 49 in `tcl-lsp-it`, and the `tcl-ide-*`, LSP, CLI, explorer, BPF, iRules and SpecTcl crates; 42 manifests gained `tcl-binding`.
- **Item 583.** The re-exports item 279 left are deleted: `value_transfer::{SourceWord, literal_template_plan}`, `var_escape::helpers`' and `var_escape::original_slots`' binding items, `shimmer::commit::{CommitState, MAX_MAY_TYPES}`, `shimmer::hints::is_numeric_compatible`, `memory_ssa::is_clobber`, `value_shapes::parse_command_substitution_*`, `connection_scope::event_resolve_context`, `lowering::declared_surface_package_loader`, `optimiser::MAX_OPTIMISER_WALK_DEPTH`, `expr_simplify::expr_has_command_subst`, with `analyser::utils`' `parse_param_list` family and `object_types`' collection-source candidates. Callers in the compiler, the `-it` crates and the docs name the owners' paths.
- **Ledgers and gates.** `deny.toml` regenerated (`crate-layer --write`); `crate-roles.tsv` has `tcl-binding	generic`; `crate-layers.tsv` puts it at layer 4a, rank 5, with `tcl-compiler` at rank 6; the layering owners list its allowed dependencies (now `foundation_owners`), and the analysis and grammar source scans name it. `module-layers.tsv` drops the 32 rows of modules that left the compiler; `module-back-edges.tsv` is regenerated (9 rows gone). `retired-api-gate` rejects `tcl_compiler::<module>` for every moved module and the item-583 spellings, and its one-oracle owners name the new files; the needles are one line each (`anywhere(..)`), which keeps the gate under the file-size limit. The owner-resolution manifest, `walkers.tsv`, `memos.tsv`, `grammar-bypasses.tsv`, `parser-callers.tsv`, the registry-axes pin, the generated `registry-axes.md` and `value-transfers.md`, and the name-resolution proof pages name the new files. `test-cleanup.tsv` lists `tcl-binding`'s 61 candidate modules under its own crate. `project-layout.md` has a `tcl-binding` row. The eight host lockfiles gained the package (additions only).
- **Owner-resolution route checker.** It now resolves an extension trait declared over a type imported from a path dependency (`use dependency::Type; trait Ext; impl Ext for Type`), with a fixture test (`extension_traits_route_for_imported_types_of_path_dependencies`).

## Tests

- Inline tests of moved files moved with them unchanged apart from paths: 311 `#[test]`s in `rust/tcl-binding/src` (55 test files renamed with their modules).
- Path-only rewrites: 671 test files under `tests/` or an `-it` crate (528 in `tcl-compiler-it`, 36 in `tcl-codegen-it`, 49 in `tcl-lsp-it`, the rest in the other `-it` crates and inline test modules of consumers). None changes an assertion.
- Deleted (item 499): `analyser::utils::tests::parse_param_list_reexport_works`, which tested the re-export item 583 removes; `parse_param_list` keeps its coverage in `tcl-compiler-it` (`it_3::signature_scan`, `it_5::unit_p12::signature_scan`).
- `retired_api_gate::tests::binding_paths_cannot_return_to_the_compiler` (new) checks the needles; two existing gate tests name `tcl_binding` for the live spellings.

## Evidence

- Done when: `rust/tcl-binding` builds; `cargo tree -p tcl-binding -e normal` has 65 crates (19 workspace crates) and no `tcl-compiler` or `tcl-catalogue`, with dev edges included too. `cargo xtask module-layers`: before (at `fbbc5877b6`) `tcl-binding` had no back-edges and the report read 125 modules, 340 references in 43 pairs; after, `tcl-binding` still has none and the report reads 92 modules (the moved ones left the compiler), 121 references in 34 pairs. `walker-ownership`, `owner-resolution` and the shared-utility contracts name `tcl-binding`'s files (with the 21 routes above unregistered).
- `make xtask-gates`: 50 of 50. Workspace `cargo clippy --all-targets -- -D warnings`: clean. `check-host-lockfiles` and `check-name-resolution-proofs`: pass.
- `cargo test -p xtask`: three failures, none from this item. `util::test_sources::tests::a_hoisted_test_module_belongs_to_its_parent` names `tcl-ide-format/src/formatting/engine/tests.rs`, which item 289 deleted upstream; the two `owner_resolution::source_internal::tests::source_routes_*` fixture tests also fail with this item's three `owner_resolution` files reverted to the base.
- `test-cleanup --check` still reports rows other items left stale (the ledger predates item 264a's test moves); this item's rows (`tcl-binding`'s 61 modules) match the inventory.
- `-it` suites at HEAD (`d0838a1e7e`; `RUST_MIN_STACK=67108864`, `TCL_LIBRARY` unset, `TCL_LSP_JIMSH` set), failures compared by test name against item 279's runs:

  | Suite | Item 279 | HEAD | HEAD-only | Note |
  |---|---|---|---|---|
  | `tcl-compiler-it` | 1,582 | 1,582 | 0 | identical set |
  | `tcl-codegen-it` | 108 | 108 | 0 | identical set |
  | `tcl-vm-it` | 58 | 58 | 0 | identical set |
  | `tcl-lsp-it` | 1,380 | 1,380 | 0 | identical set |
  | `tcl-lsp-server-it` | 37 | 39 | 2 | both pass on rerun at HEAD (twice each) |

  The two server tests (`library_indexing_public::bare_autoload_head_repeatedly_reaches_a_closed_library_definition`, a workspace-scan timeout, and `rename_public::member_rename_updates_owner_and_collision_is_refused`) sit beside known failures in the same files and passed when rerun alone, so no failure appears only at HEAD.
- Bytecode: `tcl dis` from the `tcl` CLI built at the upstream base `4d17697d2d` (every upstream change, none of this item's) and at HEAD, on 39 files (tcllib modules and Tcl's own library) for 8.4, 8.6, 9.0 and 9.1: 156 of 156 outputs identical.
- Measurement (item 90): after a one-line edit to `tcl-binding/src/command_binding/fixpoint.rs`, `cargo test -p tcl-binding --lib --no-run` recompiled 1 crate (43 s), as the design expects; `cargo check --workspace --all-targets` rechecked 362 units (304 s); 69 workspace crates depend on `tcl-binding` (normal and dev edges). The release-build latency, VM benchmark and peak-RSS measurements are CI-only and were not taken (as for items 252 and 279).

## Departures from the design

1. **`ssa::uses` stays in the compiler.** It reads `ssa::defs` (`defs_of_in_context`) and SSA's `SsaInvocationContext` and `UseClass`, and only SSA construction calls it; nothing in binding does. Only `structural_body_indices` moved, into `ir_helpers::structural_bodies`. `module-layers.tsv`'s `ssa::uses` row now follows `ssa`.
2. **No `tcl_binding::{api, native, query}` facade.** The modules keep their tree and names (`tcl_binding::command_binding`, `tcl_binding::registry_invocation::source_structure`, …), and items crossing the boundary are `pub`. Narrowing the surface to the three facade modules is item 598.
3. **The declaration records moved too** (`tcl_binding::declarations`), and `word_subst`, `execution_region`, `native_compilation_admission`, `site_claims`, `var_scoping` and `declared_frame_effects` joined binding rather than going lower: each names binding types. `contents_source` is a private module of `tcl-binding`, not `tcl-model`.
4. **21 owner-resolution consumer routes are not registered.** Each names a `tcl-binding` owner reached from a `tcl-compiler` consumer through a route the checker cannot yet follow across crates: a field in a `tcl-ir` facts slot (`module.retained_source_bindings`, `tokens.source_binding`), a `ModuleBinding` extension-trait method on the `tcl-ir` alias, or `field:self.`. The rows are listed below; item 597 teaches the checker these routes and restores them.

## Unregistered owner-resolution routes (item 597)

| Surface | Owner | Consumer module | Consumer | Route |
|---|---|---|---|---|
| Source-owned analysis cache correspondence | `RetainedSourceModuleBindings::matches_original_procedure_summary` | `crate::source_graph` | `procedure_body_for_original_call` | `parameter-field:module:retained_source_bindings` |
| Original definition-script source coordinates | `Module::retain_definition_script_source` | `crate::lowering::declarations::class_members` | `Lowerer::extract_definer_members` | `field:self.module` |
| Named declaration source SSA ownership | `RetainedSourceModuleBindings::owns_original_body_tokens` | `crate::ssa::source_view::source_selectors` | `original_source_read_at_unit` | `parameter-field:unit:ir_module.retained_source_bindings` |
| Original conditional word contents | `SourceInvocationBinding::original_authored_written_argument_value` | `crate::lowering::script_bodies::const_map` | `Lowerer::original_authored_written_argument_value` | `producer-field:Lowerer::cmd_tokens:source_binding` |
| Original procedure summary ownership | `Module::original_source_procedure_bodies` | `crate::compilation_unit::body_units` | `body_unit_entry_context` | `parameter:ir_module` |
| Original procedure summary ownership | `Module::summary_procedure_bodies` | `crate::cfg_builder::global_write_info` | `global_frame_summaries` | `parameter:module` |
| Original Logical class-body syntax | `Module::original_class_definition_body_source` | `crate::analyser::types::logical_members` | `AnalysisResult::retain_logical_class_body_sources` | `parameter:module` |
| Original Native declaration child source grammar | `OriginalNativeProcedureBody::source_children` | `crate::lowering::installed_bodies` | `Lowerer::retain_original_native_body` | `parameter:card` |
| Original source procedure formal topology for taint summaries | `Module::original_source_formal_topology` | `crate::taint::source_context` | `TaintSourceContext::formals_for_unit_body` | `parameter-field:unit:ir_module` |
| Original procedure report labels | `Module::original_procedure_report_label` | `crate::interprocedural::summary_fixpoints` | `materialise_summaries` | `parameter:ir_module` |
| Retained original source-option write advice | `SourceInvocationBinding::original_source_advice_purpose` | `crate::analyser::diagnostics::var_command::method_dispatch` | `Analyser::oo_selected_method_body` | `parameter-field:tokens:source_binding` |
| Source-owned analysis cache correspondence | `RetainedSourceModuleBindings::original_logical_source_slot_for_body` | `crate::body_analysis_capsule` | `BodyLatticeInputs::retain_correspondence` | `parameter-field:request:module.retained_source_bindings` |
| Selected lowering descriptor transport | `ModuleCommandMutations::trusts_unobserved_descriptor` | `crate::native_lowering::lower::words` | `Lowerer::command_trusted` | `field:self.mutations` |
| conditional literal body name ownership | `SourceInvocationBinding::original_materialized_footprint_for_module` | `crate::deferred_writes::supplied` | `SourceScan::original_registration` | `parameter-field:tokens:source_binding` |
| complete retained Module source correspondence | `RetainedSourceModuleBindings::matches_module` | `crate::analyser::diagnostics::var_command::dispatch_tables` | `dispatch_table_values` | `parameter-field:compilation:ir_module.retained_source_bindings` |
| complete retained Module source correspondence | `RetainedSourceModuleBindings::matches_module` | `crate::connection_scope` | `function_metadata` | `parameter-field:module:retained_source_bindings` |
| retained source taint metadata | `RetainedSourceModuleBindings::matches_module` | `crate::analyser::diagnostics::var_command::dispatch_tables` | `dispatch_table_values` | `parameter-field:compilation:ir_module.retained_source_bindings` |
| retained source taint metadata | `RetainedSourceModuleBindings::matches_module` | `crate::connection_scope` | `function_metadata` | `parameter-field:module:retained_source_bindings` |
| original per-point CFG lookup metadata | `SourceInvocationBinding::original_invocation_metadata_for_module` | `crate::analyser::diagnostics::var_command::dispatch_tables` | `dispatch_table_values` | `parameter-field:tokens:source_binding` |
| original per-point CFG lookup metadata | `SourceInvocationBinding::original_invocation_metadata_for_module` | `crate::cfg_builder::summary_candidates` | `OriginalProcedureSummaryOwners::calls` | `parameter-field:tokens:source_binding` |
| Scoped nested expression source projection | `SourceInvocationBinding::nested_expression_normalisation_source` | `crate::optimiser::propagation::command_substitution_folds` | `retained_o115` | `parameter-field:call:tokens.source_binding` |

Every surface but two keeps other registered routes; *Original procedure report labels* and *Selected lowering descriptor transport* have none until item 597. The owners' files stay named in the contract rows.

## Leftovers

- Item 597: cross-crate owner-resolution routes; restore the 21 rows above.
- Item 598: the `tcl_binding::{api, native, query}` facade, and narrowing the items widened to `pub`.
- Items 572, 573 and 582 stand.
