# Item 250: binding stops naming the analyser

**[completed]** 4 December 2026. Started 3 December 2026 from `6802d1599b` (`origin/work`, item 252 completed). The design is [step 7 of the compiler split](../../../../design/compiler/crate-split/07-binding-fixpoint.md) (§ *Design*, work list step 3); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md). Related handovers: [252](../252/README.md), [277](../277/README.md), [249](../249/README.md).

Done when (plan): the `module-layers` report shows 0 references from the `tcl-binding` modules to the `tcl-diagnostics` modules, and the body-report cache tests pass unchanged.

## Survey at `6802d1599b`

`cargo xtask module-layers`: `tcl-binding` 220 references in 38 pairs; the whole report 558 in 83. The binding → `tcl-diagnostics` rows (155 references):

| From | To | Refs |
|---|---|---:|
| `command_binding` | `analyser` | 12 |
| `command_binding` | `analyser::types::AnalysisResult` | 76 |
| `registry_invocation` | `analyser` | 16 |
| `registry_invocation` | `analyser::types::AnalysisResult` | 39 |
| `registry_invocation` | `auto_path_eval` | 2 |
| `registry_invocation` | `source_graph::current_analysis` | 4 |
| `script_binds` | `analyser::types::AnalysisResult` | 1 |
| `signature_scan` | `analyser` | 2 |
| `signature_scan` | `analyser::types::AnalysisResult` | 2 |
| `var_refs` | `analyser::types::AnalysisResult` | 1 |

Behaviour calls among them, besides the `AnalysisResult` reads: the three `Analyser::readonly_*_realm` captures in `selected_words.rs`; `build_class_hierarchy` (`project_class_cards.rs`); the `class_hierarchy::original_metadata` helpers; four `analyser::utils` source scans (`registration_abstention.rs`, `SourceDeclaredCommandContracts::for_document`); `OriginalAnalyserSourceSettings::capture`/`apply` through `configure_analyser` (`source_point_entry.rs`, `region.rs`); `path_constants` advice in `frontier.rs`; and two analyser types stored in `signature_scan` records (`OriginalInterpreterSourceLoad`, `SourceCallbackSignatureLookup`).

## As built

Commit `cf6aaccedf` (merged and pushed as `1c670da075`).

- **The trait.** `tcl_compiler::command_binding::BodyReport` (`command_binding/body_report.rs`, `Debug + Send + Sync`) is the read view binding takes of a finished report. It has per-table accessors (input, profile and registry; realm; lexer configuration and image match; the conditional region; the completed command world; scopes, classes, aliases, invocations, `source` targets, namespace references; the original procedure, class and configuration tables and the Logical cards; hosted names and variable advice; variable symbols; scoped bodies and conditional metadata; the source-word memo; the optimiser request and its module). `analyser/body_report.rs` implements it for `AnalysisResult`, each method a field read or a call of the inherent method. About 56 binding files take `&dyn BodyReport` in place of `&AnalysisResult`.
- **The four `impl AnalysisResult` blocks** are free functions: `command_binding::logical_math_function_at`, `command_binding::original_declared_self_method_template`, `registry_invocation::original_scoped_body_in_source` and `registry_invocation::original_conditional_registry_metadata_in_source`. Their callers in `tcl-lsp-core`, `tcl-lsp-server` and the `-it` crates pass the report.
- **Moved into binding:** `current_analysis` (now `command_binding::body_report::current_analysis`) and the original class metadata helpers (`command_binding::class_metadata`; `analyser::class_hierarchy::original_metadata` keeps only `source_method_reference`).
- **Moved up to the analyser:** the readonly captures are `analyser::registry_context::{capture, capture_standalone_structure, capture_package_index_survey}`; binding keeps `pub(crate)` constructors over the captured realm and input. The standalone capture computes whether the document declares stub, `supports` or `provides` directives, which `standalone_schema_abstentions` reads as a field. `Analyser::configure_for_source_point` replaces `OriginalSourcePointEntry::configure_analyser`; binding hands out the captured `OriginalAnalyserSourceSettings` and checks a supplied one. `SourceDeclaredCommandContracts::for_document` takes the document's `DeclaredSurface`, which the analyser scans. `SourceCutPathAdvice` (in `auto_path_eval`) is an extension trait carrying `path_advice_before_handler`; binding exposes `handler_head_word`. `analyse_in_extensible_host_for_test` is on `Analyser` (test-support).
- **Analyser advice on binding records.** `SignatureSource::original_interpreter_source_load` and `SignatureCommandInvocation::original_callback_signature_lookup` hold a type-erased `signature_scan::types::ProducerAdvice` (equality by value of the same type). Binding only tests presence; the analyser reads them back through `SourceTargetInterpreterLoad` and `InvocationCallbackSignature`.
- **`OriginalProjectReceiverClass`** returns its owner classes (`classes()`); the two `tcl-lsp-core` semantic-token callers build the hierarchy with `build_class_hierarchy`.
- **`ReportOutputCorrespondence`** stays in the analyser; binding's four readers take a `ReportOutputPair` trait it implements.
- Report identity is by address: `ptr::eq` on reports became `ptr::addr_eq`. Callers holding an `Arc<AnalysisResult>` pass `.as_ref()`, since `&Arc<T>` does not coerce to `&dyn BodyReport`.

Ledgers: `module-layers.tsv` lost the `source_graph::current_analysis` row; `module-back-edges.tsv` is regenerated; `retired_api_gate` rejects the retired paths (`source_graph::current_analysis`, the five moved `original_metadata::` items, `OriginalSourceRegistryContext::capture`, `OriginalPackageIndexSourceSurvey::capture`, `SourceAnalysisEntry::analyse_in_extensible_host_for_test`, `configure_analyser`, `accepts_analyser_source_settings`); the shared-utility contracts, the name-resolution proofs and the implementer guide name the new paths.

## Evidence

- `cargo xtask module-layers` after: `tcl-binding` 66 references in 28 pairs, none into `tcl-diagnostics` (all remaining rows are into lowering, SSA, analysis, unit and optimiser modules: item 279); the whole report 408 in 72. `command_binding → compilation_unit` rose from 1 to 2 (the trait's optimiser request accessor).
- Body-report cache tests (`source_analysis_cache`, `source_point_entry`, `conditional_source`, `source_load`) in `tcl-compiler-it`: 40 pass and the same 14 fail at base and at HEAD. Their assertions are unchanged (see departure 7 for two call sites). The `tcl-compiler` lib-test target did not build at base (`ProcedureInventory::unique_display` in `procedure_identity_tests.rs`); item 565, merged before the push, removed that file.
- Workspace `cargo clippy --all-targets -D warnings` clean.

## Departures from the design

1. **No `DeclarationFacts` and no `BodyReportKey`.** The trait has one accessor per table binding reads; step 5's record moves can group them later. Cache keying is unchanged: the point entry still holds the parent report and matches it as before, so the cache tests run unchanged. `BodyReportKey` is item 572.
2. **The trait reaches the unit crate.** `original_optimiser_request_owner` and `original_optimiser_source_module` name `compilation_unit` (one more binding → `tcl-unit` reference), because `original_body_syntax` rebuilds the report's own unit. Item 279 inverts it with the other unit edges.
3. **Moves in both directions.** The design moved only the realm captures up. `current_analysis` and the class metadata helpers moved into binding instead, because they read only the report; `object_types` and two `analyser::types` methods now take `&dyn BodyReport` (`analyser::types → command_binding` rose from 55 to 64, a downward edge).
4. **`ProducerAdvice`.** The design did not cover analyser types stored in binding records. Type erasure keeps the records in binding without naming the analyser; the alternative, moving `OriginalInterpreterSourceLoad` and its visibility snapshot (about 2,600 lines of `interp_visibility`) down, is larger than this item (item 573).
5. **Extension traits and trait-object pairs** (`SourceCutPathAdvice`, `ReportOutputPair`) where the design moved records, so no record changed crate.
6. **Directive scan moved earlier.** The standalone capture scans for directives up front; before, `standalone_schema_abstentions` scanned only after its cheaper refusals. The cost is one directive scan per standalone capture.
7. **Test call sites changed.** The cache tests' assertions are unchanged, but two call sites name moved APIs: `conditional_source_region_sequential_controls.rs` (`Analyser::configure_for_source_point`) and `source_structure_source_load_frontier_controls.rs` (imports `SourceCutPathAdvice`).

## Close-out

Run on `cf6aaccedf` (before merging `origin/work`) against the item-252 runs (`p252-*`), and `p277c-*` for the two suites item 252 did not run.

| Suite | Base failures | HEAD failures | Only at HEAD | Only at base |
|---|---:|---:|---:|---:|
| `tcl-compiler-it` | 1,582 | 1,582 | 0 | 0 |
| `tcl-codegen-it` | 108 | 108 | 0 | 0 |
| `tcl-vm-it` | 59 | 58 | 0 | 1 (`cross_interp_alias_e2e::vm_matches_the_pinned_cross_interp_alias_vectors`) |
| `tcl-lsp-core-it` | 1,365 | 1,365 | 0 | 0 |
| `tcl-lsp-server-it` | 36 | 37 | 2, intermittent | 1 (`preview_tickets_e2e::document_features::a_pack_declared_configuration_member_declares_no_method`) |

The two server tests seen only at HEAD are timing-dependent:
- `command_refinement_workspace_public::package_source_command_requires_an_inherited_package_edge` ("diagnostics did not settle") fails in three of four whole-target runs on a base worktree at `6802d1599b`, and in two of three at HEAD.
- `report_contracts_public::saved_decode_diagnostic_uses_the_clients_lone_cr_line_model` (diagnostic pull `ContentModified`, reason `pending`, the class of item 569) passed in all five targeted reruns at HEAD.

Gates on the final tree:
- `make xtask-gates`: 50 of 50, after regenerating `docs/generated/registry-axes.md` (the visibility site moved with `class_metadata`).
- `cargo clippy --workspace --all-targets -D warnings`: clean.
- `make check-host-lockfiles`: passes.
- `make check-name-resolution-proofs`: passes.

Leftovers:
- Item 572: `BodyReportKey`.
- Item 573: a typed home for `ProducerAdvice`.
- Item 279 still owns the binding → lowering, SSA, analysis and unit edges.
- The release-build latency measurement in design 07's *Verification* was not taken.
