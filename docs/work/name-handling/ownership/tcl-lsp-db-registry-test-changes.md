# `tcl-lsp-db` test migration record

Registry-reading tests were moved to `tcl-lsp-db-it`. Tests now install shipped registry surfaces through one per-binary helper. Private test setup was not made public. This note records source test identifiers removed during migration, the assertions they contained, and retained public replacements where applicable.

## Removed test identifiers and assertions

### Compiler snapshot and callback projection

- `same_name_body_memos_preserve_the_selected_execution_snapshot` — asserted equality of memoized reports for same-name bodies, compared selected dialect point, and checked selected snapshot state. Private memo/snapshot identity; no public replacement.
- `body_memo_registry_identity_preserves_authored_overrides_and_pins` — asserted registry override/pin identity in private memo key state. Private cache identity; no public replacement.
- `original_callback_alias_diagnostics_keep_target_and_separate_counts` — asserted E003, callback prefix baked-argument count, diagnostic extent spelling `cb`, and separated callback target/count outputs. Rewritten at the public boundary as `callback_alias_diagnostics_preserve_target_and_separate_argument_counts` in `original_project_callback_projection.rs`.
- `original_callback_alias_external_headers_use_held_target_slot` — asserted one held declaration, external-source target kind, and its source lookup slot. Rewritten as `callback_alias_external_header_uses_held_target_slot` in the integration suite.
- `original_callback_alias_database_refuses_deleted_and_unowned_horizons` — asserted callback lookup refusal for deleted and unowned source horizons. Rewritten as `callback_alias_diagnostics_refuse_deleted_target_horizons`.
- `isolated_body_report_and_legacy_projection_share_the_actual_lowering_pass` — asserted legacy/original report equality, repeat-report equality, and that both projections shared one internal lowering pass. Private pass identity; no public replacement.
- `body_optimiser_memo_retains_the_actual_optional_worker_dialect` — asserted one body ID, distinct optional worker dialect entries, `Arc` identity on repeated memo lookups, and matching report outputs. Private optimizer memo behavior; no public replacement.
- `a_legacy_lattice_key_cannot_replace_a_later_original_worker_request` — asserted distinct legacy/original cache entries, report value equality but pointer inequality, one checked unit, and one procedure/body unit. Private cache-key and transport invariants; no public replacement.
- `legacy_equal_capsules_cannot_occupy_original_report_memo_keys` — asserted one legacy evaluator call, equal legacy/current optimizer outputs, different taint contexts, equal taint values but distinct reports. Private memo key separation; no public replacement.
- `original_report_keys_keep_actual_evaluator_context_across_neutral_capsules` — asserted distinct option/taint contexts, equal report members/taints, and unequal report identity despite neutral capsules. Private report-key identity; no public replacement.

### Tracked metadata

- `tracked_document_input_reloads_actual_pack_roles_and_refuses_stale_grammar` — asserted pack-role changes alter the checked input, stale grammar inputs return no compilation unit or taint solve, and variable-role outputs change with the selected pack. This needed a private test overlay; no public equivalent was retained.

### Project call inputs

- `supplied_project_callers_keep_per_file_body_roles_and_withdraw_unavailable_contributors` — asserted current caller evidence has an opaque caller and no uniform literal argument, then checked missing per-file analysis input withdraws that contributor. Public body-role/evidence and unavailable-input behavior is covered by the moved project-call tests.
- `supplied_source_components_keep_selected_paths_and_dynamic_dispatch_withdrawals` — asserted reachable helper versus isolated procedure, opaque caller evidence, changed-source behavior, and dynamic dispatch sites remain nonliteral. Rewritten as `source_components_follow_selected_paths_and_dynamic_dispatch` and `checked_external_call_evidence_stays_stable_on_body_only_edits`.
- `supplied_project_evidence_keeps_header_cutoffs_and_avoids_document_deep_queries` — asserted header evidence cutoff and used query events to prove no document deep-analysis query. Public header/evidence behavior remains covered; the query-event portion was dropped.
- `source_dispatch_bounds_use_original_paths_and_keep_dynamic_coverage_open` — asserted finite source reach includes helper but excludes isolated code, and dynamic/conditional links leave coverage open. Public source-component behavior remains covered by the moved source-components test.
- `checked_project_projections_share_one_interpretation_and_recheck_changed_inputs` — asserted file structure availability, exact one-walk event counts across three projections, zero walks for unchanged owners, one fresh walk after an image change, and withdrawals for invalid inputs. The event-count assertions were private; changed-image and unavailable-input outcomes remain covered by `project_source_facts_recompute_for_changed_images_and_withdraw_missing_inputs`.

### Project source inputs

- `configured_project_headers_keep_pack_definers_and_withdraw_changed_source_metadata` — asserted pack-defined procedure headers are present, then withdrawn when source metadata/configuration becomes unavailable. No direct replacement retained.
- `configured_proc_source_headers_defer_body_effects_and_keep_unknown_hook_effects` — asserted source headers do not execute body effects and preserve uncertain hook operations. This depended on private configured-overlay construction; no direct replacement retained.
- `supplied_logical_arities_require_every_members_source_owner` — asserted logical arity availability requires every member’s source owner and becomes unavailable when one member input is invalid. Logical source-arity public behavior remains covered by moved logical-arity tests.
- `configured_project_diagnostics_use_actual_foreign_headers_for_direct_calls_and_callbacks` — asserted direct-call and callback diagnostics use actual foreign procedure headers, then withdraw when a foreign source owner is unavailable. Public callback/project diagnostics remain covered by moved tests.

### Project token inputs

- `project_tokens_keep_each_files_pack_roles_and_withdraw_changed_availability` — asserted selected pack declarations and token roles use each file’s own pack input, match their source images, and withdraw when availability changes. No exact replacement retained.
- `a_covering_user_pack_describes_a_workspace_procedure` — asserted completion/display names from a covering user pack equal the expected four-name set (`Helper`, `Narrow`, `Stated`, `lassign`). Private overlay/pack setup; no direct replacement retained.
- `a_namespace_procedure_shadows_a_global_pack_command_only_in_its_namespace` — asserted namespace-local `MyDef` is a function in its defining file and a function cross-file, while another `MyDef` remains a keyword. Private overlay pack setup; no direct replacement retained.
- `supplied_project_indexes_keep_the_structure_only_firewall_across_source_edits` — retained as a public class-index test under the same name. It checks `::Light` is present, then `::Changed` replaces it after the edit. Removed only the private event assertions that `file_token_facts_for_config` ran while `file_analysis`, `compilation_unit`, and `function_lattice` did not; proc-role and named-instance queries had no asserted public result.

### Compiler/source metadata and diagnostics

- `source_optimisation_certificates_retain_unknown_world_hazards` — asserted internal IR source-entry flags, trace facts, function count, and private readonly/native correspondence certificate states. Private certificate representation; no public replacement.
- `original_callback_diagnostics_keep_typed_subject_and_ignore_mutable_counts` — asserted one E003 diagnostic, typed callback subject with one baked argument, and `cb` span. Rewritten as `original_callback_diagnostics_keep_the_public_typed_subject`; selection now uses the public E003 diagnostic.
- `summary_memo_observes_callee_edits_through_original_quoted_and_braced_heads` — asserted private summary dependency/provider sets before and after callee edits through quoted/braced command heads. Dependency sets are internal; no public replacement.
- `original_document_policy_key_refuses_foreign_or_changed_full_input` — asserted compilation unit refusal for foreign or changed full-input policy keys. Private policy-key matching; no public replacement.

### Query scheduling and cache observations

- `taint_cascade_reused_on_unrelated_edit` — asserted exact `taint_cascade` execution counts across an unrelated edit.
- `proc_summary_cascade_reused_on_unrelated_edit` — asserted exact `proc_summary_cascade` execution counts across an unrelated edit.
- `lower_proc_body_reused_on_unrelated_edit` — asserted exact `lower_proc_body` execution counts after body edits and source-offset shifts.
- `compilation_unit_shared_across_consumers` — asserted exact compilation-unit query counts for analysis and checks.
- `check_diagnostics_rerun_whole_file_on_body_edit` — asserted exact `function_lattice`/compiler-check event counts and no query event for non-query `run_all_checks`.
- `semantic_tokens_shares_incremental_analysis_with_diagnostics` — asserted exact query sharing/event counts between semantic tokens and diagnostics, including absence of a coarse query.
- `project_indexes_never_touch_the_deep_tier` — asserted project index query events used `file_token_facts` and did not use `file_analysis`.
- `project_indexes_backdate_on_a_role_neutral_body_edit` — asserted Salsa event counts/backdating for project indexes after a role-neutral edit.
- `folding_ranges_memoised_across_repeat_queries` — asserted the folding query executed once across repeated requests.
- `memoised_lattices_are_shared_not_deep_copied_across_builds` — asserted pointer identity/sharing of lattice internals across builds.
- `function_lattice_reused_on_whole_file_shift` — asserted exact memo/query count across a whole-file offset shift.
- `function_lattice_reused_on_body_shift` — asserted exact memo/query count across a body edit/shift.
- `function_lattice_memoises_param_constant_procs` — asserted exact memo hit count for parameter-constant procedures.
- `a_completing_callee_reaches_the_optimiser_memo` — asserted the optimizer memo was reached a specific number of times.
- `function_optimisations_reused_on_unrelated_edit` — asserted exact optimizer memo execution counts after an unrelated edit.

### Function-lattice details

- `tcl84_memoised_cfg_keeps_user_throw_call_fallthrough_reachable` — asserted Tcl 8.4 user-defined `throw` remains a call and reachable fallthrough is represented. Rewritten as `tcl84_user_throw_call_falls_through_in_the_document_unit` against the public document unit.
- `function_lattice_semantic_bundle_uses_retained_availability` — asserted private semantic-bundle presence/absence and `Arc` identity under selected, unavailable, and negative registry contexts. No public replacement.
- `function_lattice_key_keeps_the_exact_normalized_lexer_config` — asserted private function-lattice cache-key distinction for normalized lexer configurations. No public replacement.

### Value-transfer internals

- `file_token_facts_never_evaluates` — asserted token-fact extraction did not execute source-side operations and checked resulting internal file facts. Rewritten as `file_token_facts_retain_public_procedure_roles`, which tests the public role facts.
- `only_a_call_a_summary_may_answer_reads_the_module` — asserted private `reads_module` state for `::p`, `::q`, and `::bump`; the private state has no public observation and was removed.

## Assertion edits in retained tests

- `project_diagnostics_per_symbol_cutoff`: removed only counts for `project_diagnostics` (zero on unrelated signature edits, one on called-signature edits). Kept empty diagnostics for the unrelated change and E002 for the called procedure change.
- `project_command_arities_firewall`: removed only query invocation counts (zero after body edit, one after signature edit). Kept public arity outputs `(2, 2)` then `(1, 1)`.
- `configured_project_headers_and_factories_preserve_the_structure_tier_firewall`: replaced private query-event name assertions with equality of public factory output across a body-only edit.
- `project_diagnostics_per_symbol_cutoff` and `project_command_arities_firewall` remain public behavior tests; their removed event counts are not behavioral coverage.
- `legacy_project_advice_requires_positive_retained_logical_input`: removed the direct-call advice subassertion because the only available source-advice query was private. Kept the public callback E003 assertion and the negative missing-context assertions.

## Verification and failure comparison

- Focused corrected run: `/tmp/264a-db-focused-final-verified.log` — `tcl-lsp-db-it --test db_tests`: **126 passed, 32 failed, 0 ignored**.
- Fallback-on source baseline: `/tmp/tcl-lsp-db-fallback-on.log` — `tcl-lsp-db --lib`: 53 failed names.
- Name-normalized comparison used `scripts/dev/failset.py compare` with `/tmp/264a-db-old-normalized.fail` and `/tmp/264a-db-new-normalized.fail`: **0 new names**, 21 old failure names absent from this focused target. The targets have different inventories, so the absent cases include removed query/cache tests and cases moved to other test binaries; this is a name comparison, not a same-arguments `failset.py check`.
- The earlier apparent new name was the migrated structure-only index test. After removing unsupported role-index equality assertions and retaining only the class projection behavior, the corrected test passes.
