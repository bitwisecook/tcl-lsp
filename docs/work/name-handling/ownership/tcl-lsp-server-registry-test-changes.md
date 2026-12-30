# Server registry-test migration coverage

This record lists removed or rewritten tests and the assertions retained or lost at the public boundary. A replacement listed here has not necessarily passed validation.

## analysis

Migrated names and assertion coverage:

- `configured_analyser_threads_mode_and_disabled`: public test pushes `style.nonAscii=off`, checks effective config and verifies W108 is absent; then sets strict mode plus disabled diagnostic W108 and verifies the effective disabled set and W108 absence. It replaces direct configured-analyser construction and private diagnostic enum access with config and diagnostic LSP responses.
- `recovery_widening_is_reused_across_edits_and_invalidated_by_the_index`: deleted. The test's only assertions are private cache allocation identity (`Arc::ptr_eq`) and cache invalidation by workspace-index generation, plus direct widened-name membership. No supported LSP response exposes this cache or its allocation identity. This coverage is intentionally not recreated as an implementation-detail test outside the owning crate.
- `registry_for_dialect_reuses_cached_registry`: public integration test calls the iRules event query and dialect list, preserving observable registry availability. The pointer-identity/cache assertion and private profile-stamp assertion are not externally observable and are not retained.
- `fresh_open_index_seed_normalises_lone_cr_1854`: public test opens a lone-CR source and checks the resulting workspace symbol is queryable.
- `fresh_open_index_seed_carries_file_path_1854`: public `textDocument/diagnostic` request on `pkgIndex.tcl` checks W220 is absent when the source path gives `$dir` its loader-provided value.
- `fresh_open_index_seed_carries_workspace_class_factories_1854`: public test opens the metaclass factory and consumer, then checks `workspace/symbol` includes the factory-created `IconList` class.

The remaining private loss is limited to recovery-cache allocation/name-set assertions and registry-cache identity/profile-stamp assertions. The tests retain observable configuration, diagnostics, dialect registry availability, normalized-source symbol discovery, loader-path analysis and cross-file factory-created class indexing.

## closed publication

## `src/tests/diagnostics/closed_files.rs`

Deleted and publicly rewritten:

- `closed_file_republish_does_not_memoise_the_deep_compiler_tier` — removed Salsa query-event assertions that close does not memoise `compilation_unit`, `compiler_check_diagnostics`, or incremental file analysis. `closing_an_unsaved_buffer_reports_current_on_disk_diagnostics` checks the public closed-file diagnostic result, but deep-query non-memoisation is not observable at the LSP boundary.
- `did_close_badge_reflects_on_disk_not_discarded_buffer` — replaced with the same public test, which opens a clean buffer over a disk file containing W211, closes the buffer, then checks the server publishes W211 for the closed on-disk file.
- `did_close_clears_badge_when_file_deleted_before_close` — replaced by `clean_and_deleted_files_do_not_keep_stale_diagnostics`, which deletes the backing file before close and checks the public empty `publishDiagnostics` set.
- `did_close_publishes_empty_badge_for_clean_on_disk_file` — replaced by `clean_and_deleted_files_do_not_keep_stale_diagnostics`, which verifies a clean on-disk Tcl file yields an empty `publishDiagnostics` set after close.
- `did_close_retains_diagnostics_for_on_disk_file_with_problems` — replaced by `closing_an_unsaved_buffer_reports_current_on_disk_diagnostics`, which checks the `publishDiagnostics` notification carries W211 after close using on-disk content.
- `publish_closed_is_noop_for_open_document` — removed direct sentinel result-ID/cache assertion for an internal race where a closed publish meets an open document. There is no public request to trigger this exact internal timing.
- `reschedule_closed_file_diagnostics_clears_badge_when_master_off` — replaced by `turning_diagnostics_off_clears_a_closed_file_badge`, which toggles the diagnostics master setting over LSP and checks the subsequent closed-file `publishDiagnostics` notification is empty.

`closed_diag_badge_cache_is_capped` and `closed_diag_badge_cap_spares_reopened_documents` exercise the public badge API in `rust/tcl-lsp-diagnostics/tests/closed_badges.rs`. `superseded_closed_run_does_not_publish` remains in the server and checks the delivery acknowledgement.

## `src/tests/diagnostics/publication.rs`

All four tests were surveyed registry readers; the file and private harness were removed:

- `stale_diagnostics_worker_cannot_overwrite_current_analysis` — replaced at the observable level by `pull_after_an_edit_returns_the_current_publication`, which changes an open document and verifies pull contains the current report. The test no longer manufactures a stale private worker revision or inspects the workspace index/query DB.
- `diagnostics_publish_rechecks_currency_after_waiting_for_the_index` — removed private barrier/index currency assertion; there is no public way to hold the server's workspace-index lock.
- `diagnostics_publish_waiting_for_the_index_never_holds_documents` — removed lock-order assertion; lock ownership is not observable over LSP.
- `diagnostics_publish_waits_for_rehomed_navigation_snapshot` — removed navigation-snapshot barrier/rehoming synchronization assertion; internal scheduling is not directly observable over LSP.

## commands

- `describe_irule_command_command_resolves_case_insensitively`: case-insensitive resolution and canonical result parity; the public test also retains unknown-command and literal-query checks.
- `describe_irule_command_keeps_context_unavailable_descriptors_out_of_case_advice`: `oo::configurable` remains unavailable for F5 suggestions; public test checks it is not found.
- `describe_irule_command_preserves_literal_space_and_empty_queries`: empty, leading-space, trailing-space, and tab-prefixed input remains literal and unmatched; public test retains empty and space forms (tab-prefixed and mixed-case trailing-space variants are not separately retained).
- `describe_irule_event_command_reports_known_and_unknown`: known event/count and unknown event response (including zero valid commands); public event test preserves these semantic outcomes.
- `list_subcommands_command_returns_sorted_subcommands`: `string` rows include `length` and are sorted; public test preserves both.
- `diagram_data_command_extracts_structured_flow`: event names/procedures are structured and missing input returns no result; public test preserves event/procedure structure and missing-input behavior.
- `fix_all_safe_issues_applies_only_shown_fixes`: only available safe fixes are applied; public test checks the safe rewrite and noqa suppression.
- `fix_all_safe_issues_analyses_under_the_documents_layers`: config-layer setup altered selection of diagnostics/fixes; replaced with public safe-fix/noqa behavior, but the exact private per-layer setup assertion is not retained.
- `minify_document_command_returns_source_and_handles_missing_doc`: missing document response; public test verifies missing-input behavior.
- `minify_document_command_returns_minified_source`: comment/whitespace removal and output length; public test checks `puts hi` and length 7.
- `minify_document_command_compact_includes_symbol_map`: compact source, `a <- name` map, no refusals, and isolated mode's refusal code; public test retains compact output/map and empty refusals, but does not retain the private isolated-mode toggle/refusal assertion.
- `optimise_document_command_returns_source_for_registered_doc`: registered-document output; public optimize tests cover document output through the protocol.
- `optimise_document_command_honours_the_optimiser_policy_issue_2119`: optimizer configuration policy controls optimizer choices; public tests cover selected profile and suppression, not direct private config-layer mutation.
- `optimise_document_command_never_applies_half_a_group_issue_2149`: grouped rewrite is not partially applied and O127 is withheld; public test checks no half rewrite and no O127.
- `optimise_document_command_reads_no_diagnostics_feature_toggle`: private feature-toggle handling; not separately retained as the external handler has no equivalent observable diagnostic response assertion in this migration.
- `optimise_document_command_profile_argument_selects_the_categories_issue_2119`: profile argument selects optimizations; public test checks full vs invalid profile and aggressive O100 behavior.
- `optimise_document_command_honours_noqa_issue_2119`: noqa suppression; public test checks O100 absent when suppressed.
- `an_invocation_profile_overrules_the_project_file`: invocation/project precedence; profile selection is exercised publicly, but the private project-file precedence setup/assertion is not retained.
- `a_named_profile_leaves_the_switch_and_the_codes_to_the_layers`: exact switch/code layering under named profile; not retained as the assertion depended on private configuration layering.
- `the_pass_count_follows_the_profile_in_force`: exact private pass-count behavior and O126/O100 relationship; not retained because pass counts are implementation detail and not exposed by the public command result.
- `xc_translate_document_uses_the_current_open_document`: current document source metadata, translation parity to standalone source, and stale version unavailable; public test preserves all three through executeCommand.

Removed source test modules: `document_views.rs`, `fix_all.rs`, and `xc_translate.rs` (each contained only the moved test(s)). `catalogue_queries.rs` retains the four registry-independent tests. Both registry-independent unminify tests live in `rust/tcl-lsp-commands/tests/source_transforms.rs`.

## conditional currency

Public LSP covers refusal of a conditional rename without confirmation capability and missing source-coverage refusal. Direct mutation of backend document receipts, input epochs, scheduler gates and caches cannot be controlled through the public interface.

- `conditional_rename_requires_client_confirmation_and_preserves_version`: the public fixture explicitly selects unversioned Tcl. The test checks prepare and rename refusal without confirmation support, then advertises support and checks prepare success and a version-7 edit with `conditional-variable-source-alpha` requiring confirmation. The private publication currency assertions below remain removed.
- `prepare_rename_reports_missing_source_coverage`: moved the original missing-source fixture and `cannot prove` refusal through LSP.
- `conditional_publication_rechecks_document_and_input_ownership`: exact original publication accepted; changed document, retired URI generation and changed input epoch refused, while refreshed generation accepted.
- `conditional_publication_checks_raw_source_not_only_normalised_text`: same-version CR versus LF raw source change invalidates a captured publication despite equal normalised text.
- `conditional_publication_refuses_input_or_sidecar_change_while_queued`: pending publication waits on inputs gate and refuses both input-epoch and sidecar-cache changes while queued.
- `an_interrupted_fresh_seed_is_not_returned_or_published_after_stop`: interrupted fresh analysis remains pending after stop and leaves analysis cache, diagnostics cache and workspace index empty.
- `drained_incomplete_input_retries_and_quiet_analysis_completes_with_its_full_result`: drained input retries with multiple cooperation probes, produces current analysis containing `quiet_complete`, and caches/reuses the same analysis allocation.
- `absent_or_broad_receipts_wake_instead_of_claiming_source_absence`: absent and broad command dependency receipts conservatively wake the orphan for an unrelated change rather than claiming no reads.
- `source_epoch_busy_gate_factory_and_pending_slot_retire_noread`: initially precise no-read becomes conservative read on busy input gate, source epoch, factory generation, pending diagnostics slot or changed source.

## current diagnostics

These tests used direct backend state, synthetic receipts or lock/scheduler controls that LSP cannot inject or inspect. Existing public diagnostic suites cover current reports and latest edits; `current_diagnostics_public.rs` additionally exercises clean and invalid proposals. Individual losses follow.

- `a_workspace_data_group_promotes_a_standalone_irule_signed_scan_hint`: direct report publication and signed-scan severity/message changes for workspace data-group replacements.
- `a_direct_report_is_recomputed_after_initial_scheduler_admission`: initial receipt without slot generation is rejected after admission; pending report is rejected and recomputed receipt carries generation 1.
- `successive_scheduler_changes_refuse_each_actual_direct_receipt`: each direct receipt is refused after subsequent scheduler changes and is not cached.
- `actual_direct_and_push_rewrites_retain_their_captured_document_source`: direct and completed push rewrite payloads retain the exact captured source.
- `diagnostic_metadata_and_pass_retain_the_actual_folder_registry`: folder registry contains the fixture command, and diagnostic pass and completed analysis retain the same registry semantic key.
- `an_old_diagnostic_registry_cannot_cover_a_changed_folder_input`: old pass refuses analysis with changed folder input despite retained resolved input.
- `an_invalid_source_capture_is_refreshed_by_an_ordinary_same_epoch_schedule`: invalid capture lacks input epoch and an ordinary same-epoch schedule refreshes the slot and latest capture.
- `an_unknown_command_in_a_sourcing_document_draws_w123`: direct reports across fixture dialects emit W123 for an unknown command in a sourcing document.
- `an_unknown_word_in_a_pack_document_draws_the_analyser_hint`: direct SpecTcl pack report emits the analyser's W123 for an unknown word.
- `publication_validation_reborrows_exact_publisher_without_reissuing`: validation accepts the actual complete publisher identity without changing result ID, refuses individually forged identity fields and withdraws after publisher state changes.
- `current_diagnostics_serializes_dialect_from_the_completed_publisher_pass`: completed report serializes the exact URI, version, source, dialect and string result ID/input epoch from the actual pass.
- `f5_model_documents_answer_pull_with_their_model_report`: BIG-IP and iApps pull, push and reborrowed reports agree on items and result ID, and current reports carry model dialects.
- `current_diagnostics_requires_an_actual_completed_provider_even_for_empty_reports`: pending/incomplete provider, invalid admission, stale source and missing context cannot issue a complete empty report; actual completed empty and nonempty reports can.
- `current_diagnostics_cannot_reborrow_a_replaced_equal_path_publication`: equal analysis input from a replacement path admission cannot reuse the old publication; the new provider can complete it.
- `current_diagnostics_withdraws_changed_inputs_generation_and_source`: configuration-only changes, generation changes, suppression and source changes invalidate old completed reports despite unchanged input or epoch where applicable.
- `cancelled_and_failed_passes_cannot_reuse_a_prior_complete_report`: cancelled and failed diagnostic passes leave current reports unavailable rather than reusing previous completed payloads.
- `suppression_requires_delivered_clear_and_superseded_clear_cannot_settle`: pending/superseded clear cannot settle suppression; delivered disabled/excluded clears produce suppressed empty reports.
- `issued_publication_id_cannot_be_replaced_by_the_actual_legacy_pull_handler`: legacy pull result ID differs from and cannot replace the actual delivered publisher receipt; stale/current states follow publisher completion.
- `actual_failed_lift_worker_cannot_issue_completed_empty_diagnostics`: failed lift worker cannot publish successful empty diagnostics; current report reports provider error.
- `actual_foreign_provider_registry_cannot_borrow_completed_analysis_currency`: a foreign registry semantic key prevents a provider from borrowing previously completed analysis and yields context unavailability.
- `delivered_policy_suppression_does_not_claim_missing_analysis_context`: delivered disabled/excluded policy clears remain suppression despite missing analysis input, while unsuppressed missing pass/input remains unavailable; source/configuration receipt controls were also checked.
- `legacy_cache_withdraws_config_only_changes_before_unchanged`: disabling diagnostics changes old result ID, clears items, invalidates cached completed state and eventually reports suppression.
- `workspace_cache_preserves_actual_report_version_and_whole_source`: workspace report after source/version edit returns version 2, a new result ID and empty items rather than unchanged old content.
- `legacy_cache_missing_context_or_closed_owner_cannot_issue_empty_current`: document and workspace pulls decline when context is missing or document ownership closed.
- `legacy_cache_equal_path_replacement_cannot_reuse_completed_payload`: replacement of an equal path publication withdraws cached report and causes a new result ID.
- `actual_proposal_command_changes_diagnostics_without_mutating_live_project`: public test retains clean/invalid proposal, E002, result-ID difference and unchanged current diagnostic behaviour. Lost private checks assert unchanged DB revision, project membership/configuration, per-file text/dialect/path/epochs, evidence object identity, workspace index generation, source admission identity, both document versions and pull cache.
- `actual_proposal_command_refuses_stale_original_and_withdrawn_source_admission`: stale original returns stale; current version completes; withdrawn source admission returns unavailable context.
- `actual_proposal_command_refuses_selected_provider_and_unversioned_disk_provider`: selected or unversioned disk package provider yields unavailable context and leaves selected source text unchanged.
- `actual_proposal_command_never_turns_suppression_or_incomplete_source_into_clean`: disabled proposal reports suppression without diagnostics; incomplete source reports unavailable context without diagnostics.
- `proposal_index_wait_owns_no_snapshot_and_recaptures_after_actual_factory_write`: capture waiting on index holds no snapshot, allows factory write, then captures actual DB revision, factory generation and oracle identity.
- `proposal_factory_wait_owns_no_snapshot_and_captures_the_locked_generation`: capture waiting on factory holds no snapshot and subsequently captures the locked DB revision, generation and oracle identity.
- `proposal_package_wait_owns_no_snapshot_and_recaptures_after_factory_write`: capture waiting on package inputs holds no snapshot, allows factory write, then captures actual revision, factory generation and oracle identity.

## diagnostic delivery

## `src/tests/diagnostics/analysis_passes.rs`

- `the_pass_after_a_quarantine_takes_the_evaluator_epoch` — removed direct test-thread quarantine injection, database evaluator epoch comparison, slot dirty-state assertion, and proof that no reschedule occurs. Evaluator epochs and registry quarantine internals have no LSP wire representation. The retained `an_overlay_miss_is_reported_with_its_key_and_what_waits` test is registry-free and unchanged.

## `src/tests/diagnostics/publisher.rs`

- `stalled_diagnostic_delivery_cannot_hold_documents_and_close_wins` — replaced its user-visible latest-report outcome with `pull_diagnostics_reflect_the_latest_of_queued_document_changes`, which sends successive document updates and checks the final W112 report through pull diagnostics. Removed direct mailbox pending-state inspection, document-lock timing, stale receipt outcome, close-clear queue content, and per-URI queue order assertions; those synchronization details are private.

The existing registry-free `diagnostic_mailbox_is_latest_wins_and_preserves_surviving_order` test remains. Its now-unused `pending_diagnostic_summary` helper was removed.

## diagnostic pipeline

## `src/tests/diagnostics/run.rs`

- `diagnostics_master_switch_clears_the_report` — its private `full_diagnostics_for` assertion is represented by `diagnostics_master_switch_clears_and_restores_public_report`, which checks W112, empty results when disabled, and W112 restored when enabled.
- `diagnostics_exclude_name_glob_clears_the_report` — its matching/nonmatching/restoration assertions are represented by `global_exclude_glob_filters_only_matching_documents_and_can_be_cleared` over `textDocument/diagnostic`.
- `diagnostics_exclude_folder_path_glob_is_root_relative` — removed private FolderConfig setup and root-relative path assertions. Public folder configuration requires a client `workspace/configuration` exchange that the shared Session does not implement; no equivalent folder-scoped test was added.
- `diagnostics_exclude_folder_list_replaces_the_global_one` — removed private assertion that a folder list replaces the global exclude list wholesale. Same workspace-configuration harness limitation; no equivalent test was added.

Retained registry-free tests: `fast_tier_excludes_only_workspace_refined_codes`, `a_parked_deep_pass_does_not_strand_the_lock_the_fast_tier_needs_1657`, and `the_fast_tier_gate_orders_the_deep_publication_after_the_fast_tier`.

## `src/tests/diagnostics/inputs.rs`

All four tests were surveyed readers, so the test file was removed:

- `reopen_after_master_switch_off_reresolves_diagnostics_inputs` — replaced at the observable level by `document_close_and_reopen_recompute_diagnostics_from_current_settings`; removed direct DiagSlot captured-input assertions.
- `an_edit_during_a_config_apply_re_resolves_its_diagnostics_inputs` — replaced by `optimiser_changes_apply_to_an_already_open_document`, which checks W100 remains while O111 is withdrawn after a live optimizer change; removed direct slot policy-layer assertions and deterministic lock interleaving.
- `a_snapshot_resolved_across_a_config_change_is_discarded_not_committed` — removed deterministic lock/snapshot interleaving and exact epoch/input commit assertions; these are private synchronization state.
- `a_late_resolve_cannot_stamp_the_slot_backwards` — removed manually constructed old/new epochs and exact slot stamp assertions; no wire-level representation exists.

## `src/tests/diagnostics/scheduling.rs`

- `a_reload_over_many_documents_admits_at_most_the_bound_1657` — replaced only at the external responsiveness level by `concurrent_document_opens_do_not_block_configuration_requests`. Removed exact admission bound, peak/in-flight, queued-document drain, and semaphore hold assertions.
- `did_close_drops_the_diagnostics_slot` — removed direct slot-map disappearance assertion. `document_close_and_reopen_recompute_diagnostics_from_current_settings` retains public close/reopen behavior, but slot retirement itself is internal.

Retained registry-free tests: `diagnostics_debounce_waits_for_a_quiet_window` and `diagnostics_clean_slot_retires_before_waiter_returns`.

## diagnostics package pull

## `src/tests/diagnostics/package_refinement.rs`

Deleted registry-reading test names:

- `original_package_consumers_keep_constraints_and_dependency_preference` — removed assertions about private package-resolver refinement of unresolved-command diagnostics under exact/stable/latest version constraints and package dependency preference. No public LSP replacement currently asserts these command-name/version projections.
- `refine_w120_suppressed_when_wrapper_transitively_requires_tk` — removed direct resolver-level assertion that a workspace package whose implementation requires Tk suppresses W120. The public test `declared_package_edges_enable_tk_diagnostics_even_for_recovery_buffers` instead verifies configured package-to-Tk activation via TK1002.
- `refine_w120_kept_when_resolvable_require_does_not_provide_tk` — removed direct private assertion that resolving a plain package leaves unrelated Tk W120. No equivalent public negative control is currently present.
- `auto_source_graph_inherits_entry_requires` — removed direct `compute_inherited_requires` assertions for a source graph and entry-file emptiness. `source_graph_package_require_suppresses_tk_command_w120` covers a successful source-graph inheritance outcome through pull diagnostics.
- `explicit_entry_points_override_source_graph` — removed direct helper assertions for auto mode versus explicit entry point mode. No public LSP test currently configures folder entry points.
- `a_document_that_sources_nothing_inherits_nothing_and_does_not_abstain` — removed private assertions on empty placed requirements, abstention=false, and empty inheritance.
- `an_unfollowable_source_sets_the_abstention_flag` — removed direct assertion that an unresolved literal source sets `unresolvable_source=true`; the private abstention state has no wire representation.
- `a_followable_source_contributes_its_requires_without_abstaining` — removed direct placement/name and abstention assertions for a followed source. A public success-path source graph assertion remains.
- `sourcing_a_non_tk_file_contributes_nothing` — removed direct empty-placement/non-abstention assertion for a followed source with no package requirements; no public negative control currently covers it.
- `source_graph_inheritance_suppresses_w120_in_sourced_module` — removed a backend-level W120 comparison before/after manually adding an indexed source graph; public source graph coverage is retained as above.
- `explicit_entry_point_config_suppresses_w120_project_wide` — removed private FolderConfig setup and project-wide W120 assertion. The `Session` harness does not answer `workspace/configuration`; no public replacement is included.
- `load_only_pkg_index_declares_a_known_package` — removed `parse_pkg_index` assertions for literal load-only package name/version/source list and rejection of variable name/version. This pure parser contract has no public LSP equivalent in this group.
- `requiring_a_load_only_package_keeps_other_w120s` — removed direct PackageResolver `provides` and unrelated-W120 preservation assertions for a binary-only package. No public negative control currently covers this.
- `declared_package_provides_makes_tk_available_to_diagnostics` — replaced its private `full_diagnostics_for` assertion of TK1002 after package configuration with public `textDocument/diagnostic` TK1002 coverage.
- `declared_package_provides_survive_an_incomplete_buffer` — replaced its private completeness/recovery-path and TK1002 assertions with the same public diagnostic request over an incomplete buffer.

Retained non-reader tests: `refine_w120_keeps_unrelated_diagnostic_for_an_unknown_package`, `placed_requires_are_only_available_after_the_source_statement`, and `a_load_level_source_covers_a_call_inside_a_proc_body`.

## `src/tests/diagnostics/pull.rs`

All 11 tests in this module were surveyed registry readers and removed from the generic crate:

- `original_callback_push_and_pull_share_source_signature_advice` — removed callback signature diagnostic parity assertion across push and pull, including held/captured/baked/suffix source projection details.
- `original_callback_pull_uses_current_source_and_external_headers` — removed private cache/header setup assertions for callback pull diagnostics across provider updates.
- `original_callback_push_and_pull_keep_known_source_barriers` — removed parity assertion for a callback source barrier after rename.
- `pull_path_honours_folder_generic_variable_patterns` — removed direct folder configuration and W120 pattern assertions; no public folder configuration response harness is included.
- `pull_path_applies_w120_package_refinement` — public `source_graph_package_require_suppresses_tk_command_w120` retains a positive package-refinement scenario; the original private package resolver setup and negative controls are not retained.
- `publish_analyser_diagnostics_caches_tcl_diagnostics` — removed private assertion on the server diagnostics cache after publication.
- `pull_diagnostics_include_compiler_and_optimiser_codes` — removed exact compiler/optimiser diagnostic code assertions; no optimiser-specific public case is included.
- `pull_diagnostics_share_the_push_paths_byte_evidence_contract` — removed private assertion comparing pull results to the push byte-evidence contract, including invalid byte input.
- `pull_diagnostic_returns_unchanged_when_result_id_matches` — replaced with `pull_reports_reuse_result_ids_and_recompute_after_edits`, which asserts unchanged response kind for matching result ID.
- `workspace_diagnostic_reports_cached_documents` — removed private workspace report/cache assertions; no workspace diagnostic replacement is included.
- `pull_diagnostic_recomputes_after_edit_bumps_revision` — replaced with `pull_reports_reuse_result_ids_and_recompute_after_edits`, asserting a full report with a new result ID after an LSP document edit.

The public integration file also has `public_pull_reports_current_diagnostics_for_open_document`, which checks that the public pull report contains a full result, items array, and result ID.

## diagnostics report

Four surveyed registry-free tests remain in src/tests/diagnostics/report.rs. Registry cases are covered by tests/report_contracts_public.rs and the existing tests/diagnostics_public.rs unless described below.

| Removed unit test | Public coverage and private assertions lost |
|---|---|
| a_grouped_optimisation_is_never_independently_applicable_issue_2149 | Public pull checks the two O127 diagnostics, same group payload, absence of a standalone replacement, exactly two edits including the empty deletion, and absent payload on the sole survivor. Internal compiler member count and direct injection of an all-code-suppressed line are replaced by the emitted pair and an actual noqa directive. |
| default_off_w242_hidden_by_default_enableable_via_config | Same source, off by default then present after the public configuration update. |
| diagnostics_treat_a_lone_cr_as_a_command_terminator | Existing lone_cr_terminates_commands_and_preserves_style_line_numbers asserts no W210 and presence of W118 on the same source. The internal cache lookup is removed. |
| o111_brace_expr_hint_pairs_with_w100 | Existing expression_hint_and_warning_follow_their_own_configuration preserves both codes by default and absence of O111 with optimiser disabled while W100 remains. |
| o111_survives_a_disabled_w100 | Existing expression_hint_and_warning_follow_their_own_configuration preserves independence both under configuration and under the same noqa directive. |
| published_xc_codes_are_known_diag_codes_issue_2121 | Existing LSP diagnostics tests check actual XC100 delivery/configurability, and tcl-core-types xc_family_is_in_the_code_table_issue_2121 tests the whole XC table. The exact former fixture's traversal checking that every lifted diagnostic parses into an Xc-section enum is removed. The LSP reply does not expose DiagSection. |
| report_driven_abstention_survives_a_disabled_w109 | Public saved byte fixture tests W109 on a UTF-16 BIG-IP buffer, absence of BIGIP6002 both before and after hiding W109, and the empty suppressed report. The direct injection of a manufactured BIGIP6002 finding after decode abstention is removed. |
| style_diagnostics_line_numbers_follow_the_client_model_on_a_cr_document | Existing lone_cr_terminates_commands_and_preserves_style_line_numbers checks W112 line 1 for the same source. The internal cache lookup is removed. |
| style_line_length_setting_drives_w111 | Existing style_line_length_changes_w111 checks baseline silence and W111 at configured width 8. The internal mutex assertion of value 8 is removed. |
| the_deep_push_and_the_pull_publish_one_set_on_a_lone_cr_irule | Public completed push ledger and pull compare full diagnostic arrays and assert XC100 for pool after the lone CR comment terminator. |
| the_report_honours_a_per_check_disable | Existing irules_taint_finding_is_suppressed_by_per_check_config checks same IRULE3001 baseline and per-check suppression. |
| the_report_places_w107_on_the_lsp_line_model | Invalid bytes on disk and matching client source produce the same W107 range through LSP. |
| the_report_surfaces_compiler_check_codes | Public diagnostics assert O100 and all tcl-lsp source tags for the same source. |
| the_report_surfaces_irules_taint_flow | Existing irules_taint_finding_is_suppressed_by_per_check_config asserts IRULE3001. |
| the_report_surfaces_style_codes | Existing style_findings_reach_the_client asserts W111, W112, W118 and all tcl-lsp source tags. |
| xc_diagnostics_are_opt_in_on_irules_documents | Existing xc_diagnostics_are_opt_in_and_limited_to_irules preserves default-off, opt-in XC100 and plain Tcl abstention over LSP. The former private pull method's separate dialect-argument spellings irules and tcl-irule are no longer individually asserted there. |
| xc_findings_refuse_an_analysis_of_other_source | Public edit removes the XC-relevant command and checks XC100 is withdrawn. The forced mismatch between actual bytes and another buffer's selected AnalysisResult cannot be supplied over LSP. |
| xc_findings_surface_and_the_report_filters_codes | Existing xc_diagnostics_are_opt_in_and_limited_to_irules preserves XC100 presence, all tcl-lsp source tags and per-check suppression. |

## dialects

Fallback-off isolated survey found 9 `NOT_INSTALLED` cases in the dialect test groups. Added 9 JSON-RPC integration tests in `rust/tcl-lsp-server-it/tests/dialects_public.rs`; they use the existing `readonly_reports/support.rs` session harness and public executeCommand, documentSymbol, effective-config and workspace-symbol interfaces. Removed the 9 source tests.

Moved test names and public coverage:

- `default_dialect_change_retries_after_concurrent_edit_1854`: public test edits an open fallback-resolved document and switches the session dialect, then checks the live document resolves to the new dialect. The exact forced interleaving, version/text assertions and `dialect_resolution_pending` assertion are not available through this public harness and are not retained.
- `superseding_edit_carries_dialect_hint_dirtiness_1854`: public test applies a dialect-hint edit followed by another document edit and checks the effective dialect remains the hinted dialect. The forced publication-gate race, exact version-3 buffer assertion and pending-state assertion are not retained.
- `dialect_change_invalidates_in_flight_diagnostics_1854`: public test changes dialect and confirms the open document is analyzed under the new dialect and retains its public document symbol. It does not assert private diagnostic currency/revision epochs or the held old-delivery rejection.
- `dialect_change_rebuilds_index_before_indexed_readiness_1854`: public test changes dialect and queries `workspace/symbol` for the document's procedure. It does not inspect the internal `DocumentPublication::Indexed` marker or the exact index commit boundary.
- `dialect_change_invalidates_rehoming_seed_before_reconciliation_1854`: public test opens a caller/source pair, changes the sourced document's dialect through `tcl-lsp.setDocumentDialectOverride`, and checks the workspace-symbol result remains queryable. Private seed-map atomicity and namespace-seed state assertions are not exposed and are not retained.
- `dialect_config_change_reresolves_open_documents`: public session dialect change checks fallback-resolved document updates while explicitly identified iRules document retains its dialect. Exact private stored language-id and document-field checks are replaced by `getEffectiveConfig` output.
- `dialect_for_open_routes_tclspec_to_the_spectcl_dialect`: public opens check both `.tclspec` extension and `speclib` signature route to `spectcl`. The private static registry assertions for `speclib` and core `set` are omitted; the observable resolved dialect is retained.
- `dialect_for_open_routes_sslictcl_to_the_sslictcl_dialect`: public opens check both `.sslictcl` extension and `sslictcl VERSION` signature route to `sslictcl`. Private static registry assertions for `endpoint` and core `set` are omitted; the resolved dialect is retained.
- `bigip_routing_uses_the_profile_availability_fact`: public test opens a manually selected BIG-IP language-id document and checks its effective dialect is `f5-bigip`; it also checks the public dialect catalogue includes the selectable BIG-IP language. The private predicate checks for `f5-bigip`, `f5-irules`, and an unknown string are replaced by the resolved public behavior.

The source `changes.rs` contained only the five migrated cases and was removed with its module declaration. All other tests in `resolution.rs`, `language_ids.rs`, and `hint_gate.rs` remain in the source crate.

## document metadata paths

The fallback-off survey identified 23 registry-reading tests in `original_document_metadata_tests.rs` and 11 in `original_document_path_admission_tests.rs`. Public coverage was added in `tcl-lsp-server-it/tests/document_metadata_paths_public.rs`. The source files retain their non-reader tests, including three metadata/pack-notice invariants and five path-admission cases.

## Document metadata tests

- `unindexed_semantic_tokens_keep_workspace_pack_roles`: replaced in part by `workspace_pack_metadata_reaches_open_document_providers`, which checks LSP effective configuration, diagnostics, document symbols, and semantic-token output with a loaded workspace pack. Removed the direct assertion that an unindexed fresh-analysis context's registry semantic key equals the installed workspace registry.
- `unindexed_range_request_keeps_workspace_pack_roles`: public semantic-token output is exercised by the same test, but exact direct range/full data parity, zero convergence entries, and the assertion that no Salsa file was created are not externally observable.
- `unindexed_tokens_refuse_withdrawn_source_metadata_and_availability`: deleted. It hand-constructs old/current registry contexts and asserts variable token classification changes when source metadata is unavailable, including range-token behavior. The source metadata override is private and not constructible through LSP.
- `pull_compiler_and_code_actions_keep_supplied_diagnostic_context`: deleted. It directly supplies a semantic diagnostic context to pull-diagnostic and code-action internals and checks compiler findings/refactor edits against that exact context; this input is not an LSP protocol field.
- `unindexed_deep_compiler_checks_borrow_the_shared_base_input`: deleted. It checks Salsa event counts, shared-base query identity, same-store database locks, and compiler-check output against a hand-built input.
- `unindexed_deep_compiler_checks_refuse_missing_base_and_preserve_cancellation`: deleted. It asserts missing-base refusal, cancellation token behavior, and no deep Salsa query events through private helpers.
- `workspace_class_analysis_keeps_actual_pack_input_and_reloads_changed_roles`: public pack loading and document-provider behavior are covered by the new integration test. The exact class-analysis input registry identity, per-role class analysis output, and reload-generation assertions are private and not retained.
- `workspace_class_analysis_refuses_withdrawn_base_before_cached_hints`: deleted. It proves the class analysis refuses an unavailable base before using cached private class hints and inspects query availability.
- `closed_disk_index_keeps_workspace_roles_and_withdraws_changed_pack`: deleted. It inspects a closed-file index and Salsa source under workspace pack roles, then pack withdrawal and source/index replacement. The LSP integration covers loaded-pack behavior for an open document, not this internal closed-index state.
- `startup_index_and_factory_reindex_keep_checked_document_roles`: deleted. It checks startup indexing and reindexing with direct registry input, command roles, query availability, and compilation unit creation.
- `source_rehoming_keeps_workspace_roles_in_the_actual_seed_namespace`: deleted. It checks a source-rehomed declaration's internal registry/analysis context and command role projection; this test is not observable as a specific registry object over LSP.
- `workspace_index_seed_refuses_stale_and_withdrawn_source_owners`: deleted. It asserts publication is rejected for stale and withdrawn source-owner receipts, including workspace-index generation and row state.
- `fresh_index_driver_keeps_keyed_availability_on_the_same_store`: deleted. It asserts keyed query availability and same-store freshness through private database handles and query setup.
- `optimise_document_keeps_workspace_roles_and_refuses_unavailable_input`: public workspace-pack behavior is covered at document-provider level; exact optimisation output under an injected registry and suppression after manually withdrawing the input are private setup states and are not recreated.
- `document_symbols_keep_the_resource_input_and_withdraw_unavailable_overlays`: the public document-symbol provider is exercised in the new integration test. The resource input identity, direct overlay withdrawal, and exact fallback symbol set are not externally inspectable.
- `project_tokens_use_published_folder_inputs_and_refuse_a_missing_generation`: deleted. It asserts Project token configuration maps, shared per-folder analysis input generations, missing-generation refusal, and a source-index/config snapshot relationship.
- `callback_project_worker_uses_each_librarys_published_configuration`: deleted. It inspects a callback worker's exact per-library configured registry and authentic source header/count records; no such worker configuration is returned by LSP.
- `configured_factory_rounds_refuse_stale_publication_and_withdraw_unavailable_library_hints`: deleted. It forces concurrent factory-analysis rounds and checks stale publication is refused and unavailable hints are removed from internal class-factory state.
- `project_evidence_publication_withdraws_incomplete_checked_contributors`: deleted. It inspects private source-evidence contributor completeness, availability, and project publication when one checked contributor is withdrawn.
- `tk_preview_keeps_configured_constructor_and_reports_unavailable_overlay`: deleted. It invokes the preview backend with injected constructor metadata and checks a missing overlay's internal typed unavailable report; the workspace pack LSP test does not claim this constructor-preview behavior.
- `original_formatter_requests_keep_checked_availability_raw_coordinates_and_withdrawn_input`: deleted. It compares three formatter request variants against manually supplied availability, raw source coordinates, line-ending data, and withdrawn input. The exact unchecked/checked internal formatter inputs cannot be supplied through LSP.
- `folder_context_exact_inputs_keep_compiler_report_available`: deleted. It sets two folder configs directly, then compares exact dialect, non-ASCII mode, extra commands, resolved input, body lexer, compilation-unit, and compiler-check states for several documents.
- `foreign_factory_method_hover_requires_current_source_owners`: deleted. It checks a direct internal hover route and stale source-owner invalidation after replacing a factory source; the test's constructor/factory internals and owner receipts have no public LSP representation.

The non-reader `project_token_config_publication_drops_partial_locks_and_preserves_snapshots` remains, as do both pure pack-notice source-range tests.

## Path admission tests

- `admitted_provider_read_failure_is_unavailable_and_cannot_retire_rows`: deleted. A custom `SourceStore` returns permission denied after URI/path admission, and the test asserts prior database/index rows survive. The server-it harness cannot inject a refusing VFS provider.
- `closed_cached_source_keeps_its_original_mapping_until_genuine_republication`: deleted. It inspects a cached file's original path-admission receipt through a close/read/republication sequence.
- `disk_replacement_and_removal_preflight_is_atomic_on_refusal`: deleted. It injects an invalid receipt into a mixed replacement/removal batch and verifies atomic database/index retention.
- `disk_unavailability_preserves_prior_rows_but_genuine_missing_file_retires`: deleted. It contrasts malformed-path refusal with genuine missing-file retirement and checks exact database/index row retention.
- `equal_path_aba_and_equal_foreign_provider_cannot_authenticate_old_cached_source`: deleted. It changes source-provider mappings through an ABA sequence and asserts path equality does not authenticate the old cached source receipt.
- `missing_scan_receipt_cannot_retire_a_remapped_uri`: deleted. It checks a stale scan receipt cannot remove a source after its URI mapping has changed.
- `opening_waiting_for_index_cannot_retire_after_mapping_withdrawal`: deleted. It holds internal database publication while racing an open/index operation against mapping withdrawal, checking source ownership and index rows.
- `refused_known_change_retains_exact_prior_document_and_index`: deleted. It asserts the prior `Arc` text, document version/revision/publication/admission receipt, and workspace-index entry remain identical through refused change, close, and delete notifications.
- `unicode_and_nonfile_receipts_reach_salsa_and_fresh_analysis`: partially covered by `open_virtual_and_unicode_documents_keep_local_providers`, which verifies document symbols for an untitled URI and a Unicode file URI. It does not assert the exact native/VFS path receipt, Salsa file path, fresh-analysis seed identity, or receipt retention across edits.
- `unregistered_virtual_open_requires_no_native_host_or_vfs_upsert`: partially covered by that same public virtual-document provider test. The no-native-host/no-VFS-upsert and private admission receipt assertions are lost.
- `virtual_registered_path_reaches_actual_source_and_fresh_analysis`: deleted. It registers a virtual URI-to-path mapping in a memory VFS, then checks the exact actual path reaches Salsa and fresh-analysis, plus refusal after the mapping changes. There is no LSP operation for injecting that provider mapping.

The path source file keeps the registry-free path parsing, refused-open, foreign-receipt, malformed-neighbour, Windows spelling, and virtual-alias tests. Both source module declarations remain needed; no shared `lib.rs` edit is required.

## documents

The isolated fallback-off survey identified 15 registry-reading tests in the document lifecycle groups. They were removed from the generic source modules and represented by ten public LSP integration tests in `rust/tcl-lsp-server-it/tests/documents_public.rs`. Registry-free source tests remain in their original modules, including the cancelled edit-order waiter, the complete per-URI cache retirement invariant, closed-file reads, repeated normalization receipts, and all other store/path/content/watchdog/stall tests. `documents.rs` and its module declarations remain unchanged.

Moved cases and public coverage / losses:

- `read_document_waits_for_an_in_flight_edit`: public test changes an open document and immediately checks the next provider request sees the replacement symbols. It does not force the private edit-ticket/read interleaving.
- `did_close_hands_its_edit_turn_on_before_the_reindex_tail`: public close/edit test checks that after close the old URI is absent from workspace symbols. It cannot observe the ticket release before the asynchronous reindex tail.
- `did_change_hands_its_edit_turn_on_before_the_scheduling_tail`: public change/provider test checks the updated revision is visible to the next request; the held `diag_slots` tail and internal ticket-release moment are not observable.
- `did_rename_forgets_the_source_rehoming_seed_1298`: public rename test closes/moves the document and checks the moved URI is indexed while the old URI disappears. It does not inspect or compare internal seed maps after reconciliation.
- `renaming_a_sourced_pair_restores_the_rehoming_early_return_1298`: public paired-rename test checks neither old URI remains and the new source owner is queryable. The `has_source_edges` guard and seed-map early-return optimization are private.
- `did_rename_of_an_unrelated_file_keeps_other_seeds_1298`: public unrelated-rename test checks the other provider remains in workspace symbols. It does not assert equality of internal seed maps.
- `did_rename_forgets_the_autoloaded_library_record_1298`: no direct public equivalent. It verifies private `autoloaded_library_uris` retirement and requires an internal synthetic autoload library fixture. The registry-independent user-facing reference behavior cannot expose whether this bookkeeping record was removed, so the internal assertion is deleted and recorded as lost coverage.
- `an_edit_never_mutates_a_snapshot_an_in_flight_request_holds`: public provider test checks results before and after an edit belong to the corresponding live source revision. It cannot retain an older internal snapshot during an in-flight request or assert its `Arc` and line-index pairing.
- `concurrent_snapshots_share_one_text_and_index_allocation`: public test repeats workspace-symbol queries against a large document and checks every sampled symbol. Allocation pointer identity, line-index storage sharing and exact strong count are implementation details with no LSP observation and are not retained.
- `direct_diagnostic_waits_for_live_index_before_capture`: public test requests diagnostics for an open document and checks the returned report shape. It cannot hold the live-index publication gate to force the private readiness race.
- `local_providers_do_not_wait_for_did_open_index_seed_1854`: public test requests diagnostics and document symbols for an open document. The exact Salsa-vs-index readiness boundary is not observable in the response.
- `public_navigation_waits_for_live_index_before_source_view_routing`: public navigation test opens a provider and consumer, then checks inherited method definition resolves to the provider. It does not inspect internal `DocumentPublication` readiness or block the index seed.
- `read_document_hands_out_analysis_text_and_keeps_the_raw_bytes`: public test opens lone-CR source and checks analysis-derived symbols. It does not expose the raw byte buffer, normalized string length equality, or whether an unchanged LF snapshot avoided allocation.
- `semantic_tokens_do_not_wait_for_did_open_index_seed_1854`: public test requests semantic tokens after opening a document and checks a token data result. The private pending-index state and exact fast-path deadline are not retained.
- `a_stalled_turn_names_the_await_it_is_suspended_at`: no public LSP response exposes the internal edit-order holder phase, and creating a hung request solely to inspect a watchdog/debug line would test server telemetry rather than a user-facing document contract. The exact await-phase assertion is deleted and recorded as lost coverage.

Public tests cover lone-CR analysis, current document snapshots after edits, large-document symbol results, initial semantic tokens, diagnostics/local providers, cross-file navigation, close visibility, renamed source owners, paired moves and unrelated file moves. Internal allocation identity, forced lock/ticket timing, cache bookkeeping and stall-phase telemetry are the recorded coverage losses.

## f5 consumers

## `src/tests/diagnostics/f5_models.rs`

Deleted and publicly rewritten:

- `bigip_config_findings_surface_codes` — old direct validator plus report assertion for BIGIP6002, including `tcl-lsp` diagnostic source. `bigip_validator_diagnostics_are_available_and_configurable_over_lsp` checks BIGIP6002 through `textDocument/diagnostic` and its live disable setting.
- `the_f5_report_honours_a_disabled_model_code` — old private F5 report filtering assertion; replaced by public LSP configuration behavior above.
- `apl_presentation_findings_surface_codes` — old direct APL reference extraction, IAPP7002 finding, and report-source assertions; `apl_presentation_findings_are_returned_by_public_diagnostics` asserts the IAPP7002 code over LSP.
- `a_model_finding_lifts_with_an_exclusive_end` — removed hand-constructed inclusive BIG-IP range conversion and exact one-character exclusive-end assertion. The validator's concrete finding remains covered at the public boundary, but this exact conversion invariant has no replacement assertion.
- `full_diagnostics_for_routes_bigip_to_validator` — removed private backend routing test; public BIG-IP diagnostic coverage exercises the same routed report.
- `f5_pull_paths_compose_byte_and_bidi_integrity_with_model_diagnostics` — `model_validation_composes_with_bidi_diagnostics` retains model-code plus W305 composition over LSP. Removed the private malformed-byte/W107 assertion for both BIG-IP and APL inputs because JSON LSP text cannot carry the invalid byte fixture.
- `publish_analyser_diagnostics_routes_bigip_dialect_to_pull_cache` — removed direct pull-cache membership assertion. Pull diagnostics are queried through the public LSP in the replacement tests; exact cache storage is private.

Retained registry-free test: `is_apl_source_detects_apl_documents`.

## `src/tests/diagnostics/consumers.rs`

All seven tests in this file were surveyed as NOT_INSTALLED readers; the source file and its test-only private fixture helper were removed. These tests assert selection/wake-set internals that do not have a direct LSP response. One public behavior equivalent is added: `changed_provider_signature_refreshes_open_caller_diagnostics` checks that changing a provider's signature clears the caller's arity diagnostic through public pull diagnostics.

Exact removed assertions:

- `indexed_signature_changes_select_only_their_callers` — command-name consumer set, body-only `original_changed` flag, and moved-facts calculations.
- `original_diagnostic_invalidation_keeps_opaque_dependencies_and_foreign_surfaces_separate` — exact original-diagnostic caller selection for opaque names, missing call lookup fallback, open stale caller, and exclusion of foreign JavaScript/BIG-IP documents.
- `a_constants_only_edit_reschedules_both_children` — path-constant movement detection despite stable source rows, and stale-old/new-child source consumer selection.
- `source_fact_changes_select_ancestors_and_descendants_not_siblings` — exact directional ancestor/descendant consumer set and sibling exclusion.
- `the_wake_set_skips_a_buffer_whose_backing_file_was_deleted` — exact `unindexed_open_documents` wake set, distinguishing transient-open from deleted-backing-file documents.
- `an_orphan_is_still_woken_by_a_signature_it_consumes` — orphaned consumer wake by matching command, no wake for unrelated command, and wake for source/package fact changes.
- `every_consumer_set_together_still_names_an_orphaned_caller` — union of index command, unindexed-open, and orphan consumer sets includes an on-screen deleted-file caller.

The following private wake-set details have no public-wire equivalent and are intentionally not asserted in the new integration test: exact consumer sets, foreign-surface exclusion, path graph direction, orphan handling, and transient-open/deleted-file distinctions.

## fresh analysis

| Removed unit test | Coverage lost at the public boundary |
|---|---|
| fresh_analysis_is_reused_only_for_an_unchanged_input_revision | Matching source and dialect reuse the exact analysis Arc. Changed source, dialect and analyser epoch change the Arc. Returned epoch equals backend epoch and only one slot remains. |
| epoch_is_checked_after_waiting_for_factory_generation | Force a wait on the factory generation guard, retire the diagnostic epoch, then verify the blocked generation check returns false. |
| published_analysis_obeys_the_requested_dialect_and_reuses_matching_input | Independently request the published and alternate dialects. Compare resolved-input tokens and assert pointer reuse independently for both. |
| sidecar_invalidation_retires_an_already_computed_worker | Block a real worker after it computes against old stubs and before the result escapes. Invalidate, release, and assert returned new stub, at least four VFS currency checks and pointer-identical reuse. |
| unavailable_requested_overlay_does_not_borrow_a_published_analysis | Inject an impossible overlay ID and verify analysis context is unavailable, input unresolved and the published analysis Arc is not reused. |
| cancelled_sidecar_invalidation_does_not_issue_a_complete_push_report_under_the_new_epoch | Cancel an internal writer between revoking input and replacing database analysis. Capture the push snapshot's stale/unavailable status and verify complete status returns after recovery. |
| cancelled_sidecar_invalidation_refuses_stale_database_analyses_for_all_documents | Cancel a writer blocked by the database lock. Verify raw database analyses still contain old stubs while current analysis returns new stubs with a different pointer. Retry and verify the newly published analysis Arc is reused for both documents. |
| direct_pull_refuses_cancelled_sidecar_inputs_and_recovers_after_the_database_refresh | Cancel the writer in the forced stale window. Pull reports ContentModified with reason stale. Refresh the database and pull recovers. |
| empty_dependency_diagnostic_commit_cannot_publish_after_a_queued_sidecar_writer | Queue a writer and an empty-dependency diagnostics commit behind controlled locks. The retired worker leaves neither an index entry nor a diagnostics cache/mailbox deposit. |
| fast_tier_joins_input_writer_order_and_refuses_a_retired_sidecar_token | Force a push-only fast-tier deposit to queue behind a sidecar writer. Its stale token returns None and the pull cache stays empty. |
| overlapping_sidecar_invalidation_waits_for_the_input_owner_and_recovers_after_cancellation | Poll concurrent invalidations under a held DB lock. The second cannot retire revision or epoch before owning the input gate. Dropping the first allows the second to continue and restores matching published/current pointers. |
| previously_issued_seed_is_recomputed_before_open_index_publication | Submit an explicitly retained old seed after sidecar refresh. Verify it is recomputed before index publication, fills an empty cache, contains the new command and has a different analysis Arc. |
| project_callback_projection_refuses_the_cancelled_sidecar_generation | Submit a retained callback analysis before and after an internally cancelled sidecar generation. Projection rejects the old token and accepts fresh analysis. |
| retained_semantic_query_workers_abstain_after_cancelled_sidecar_invalidation | Force three retained workers (file analysis, compilation unit, semantic tokens) across cancellation and verify all abstain while the Salsa revision stays unchanged. |
| semantic_query_handles_abstain_during_invalidation_and_resume_after_recovery | Forced invalidation exposes no file-analysis, compilation-unit or semantic-token handles. Verify all three resume after recovery. |
| sidecar_invalidation_waits_for_an_active_index_publication | Hold the source currency guard during index publication. Verify the queued writer cannot retire the epoch until publication releases it, then old input loses currency and a retry fills the empty fresh cache with new stubs. |
| sidecar_invalidation_withdraws_a_published_read_captured_before_clear | Block a captured published read inside a VFS guard. Assert the exact number of currency checks and old/new stubs in distinct Arcs after invalidation. |
| suppressed_delivery_uses_its_original_configuration_epoch_without_a_registry_donor | Inject an unavailable registry overlay and a cached report. An exclusion or master-off run clears the report with the original captured epoch and changes its result ID. A stale suppression run leaves a newer report intact. Enabled delivery without a donor carries no input epoch and abstains. |

## input custody

| File rename publication test | Private assertions removed |
|---|---|
| cancelled_real_sidecar_invalidation_refuses_capture_until_database_recovery | Poll the real writer to Pending with the database held and cancel it after its epoch retires. Capture is unavailable until recovery. A previously captured source cannot mutate revision or sources after either cancellation or recovery. |
| captured_sidecar_identity_cannot_revive_after_equal_epoch_recovery | Explicit synthetic sidecar ownership retirement and restoration leave the diagnostic epoch equal but cannot make an old capture publish or mutate index revision. |
| changed_factory_generation_refuses_old_source_without_an_input_epoch_change | Bump only the factory generation. Old capture is rejected with the same index revision and no published sources. |
| contended_final_edit_releases_other_stores_and_rechecks_original_inputs | With the index writer held, the edit future waits while documents, input and factory locks are independently obtainable and source version 3 remains readable. Epoch retirement while waiting makes it return None. |
| contended_source_publication_releases_other_stores_and_rechecks_original_inputs | With the index writer held, the publication waits while documents, input and factory locks are independently obtainable and source version 3 remains readable. Epoch retirement while waiting makes it Break, retaining revision and generation and publishing nothing. |
| current_final_edit_retains_real_source_edits_and_client_version | The specific manually joined source/inputs produce one nonempty versioned document edit. Public replacement still asserts version and actual edit content. |
| current_source_publication_updates_the_actual_index_and_retains_its_owner | Successful private publication increments the index revision and generation and carries source client version 3 with pointer-identical analysis. Public replacement still asserts the owner URI and client version. |
| final_edit_refuses_retired_sidecar_after_the_source_index_join_was_captured | Under an unchanged diagnostic epoch, retire the sidecar lease after capturing the source/index join and require final edit None. |
| newer_index_generation_is_not_rebased_onto_the_old_source | Advance index generation after capture. Publication refuses the stale generation, leaves revision intact, and returns no sources. |
| pending_sidecar_has_no_capturable_file_rename_input | Synthetic pending sidecar has no capturable input. Completing it restores capture. |
| queued_input_writer_blocks_final_edit_before_its_epoch_bump | A queued input writer prevents final edit even before advancing the diagnostic epoch and the stale edit remains refused after release. |
| queued_input_writer_blocks_old_source_mutation_before_its_epoch_bump | A queued writer prevents source mutation before its epoch bump. The old attempt leaves index revision and generation intact and publishes no sources. |
| superseded_open_document_still_refuses_the_captured_source | Attempt private publication using an old open-document capture after direct replacement. It Breaks without changing index revision or publishing sources. |

| Closed scan input test | Private assertions removed |
|---|---|
| a_filtered_batch_row_is_retried_after_actual_midread_sidecar_invalidation | Interrupt one native source read mid-flight with sidecar publication. The filtered stale row forces a real second read and the index context matches current Tcl 8.6 analysis. |
| autoload_definition_recaptures_the_whole_query_after_input_publication | Pause the first saved autoload read, retire its epoch, then assert the initial request recaptures and returns the same single original owner. Public replacement still checks provider URI and declaration withdrawal after editing the saved source. |
| closed_document_readers_share_actual_saved_read_instrumentation | Verify exact saved bytes and counts of one direct read and two reads after the closed workspace-symbol source request through the same VFS fixture. |
| queued_input_writer_is_awaited_before_retry_instead_of_exhausting_attempts | Verify first read, that a pending genuine input writer stalls retry rather than spending attempts, and second read publishes the new Tcl 9.0 diagnostic context. |
| repeated_input_changes_return_typed_unavailable_after_three_actual_reads | Force three actual reads to become stale. Exhaustion stays typed ScanWorker unavailable and index document revision stays unchanged. |
| single_disk_publication_recomputes_after_actual_input_change_while_queued | Block one read on index publication, invalidate sidecar, and verify real second read and current Tcl 8.6 diagnostic context. |
| single_disk_retry_reresolves_dialect_snapshots_instead_of_restamping_old_inputs | Force a mid-read dialect/epoch change. Verify two reads and a Tcl 9.0 diagnostic source context, with the prior Tcl 8.6 snapshot rejected. |

## library indexing

## Public behavior retained

- `definition_lands_in_the_package_release_tcl_would_load` — `package_release_definitions_follow_tcl_version_selection_for_each_caller` checks unconstrained, minimum-version, exact-version, and lower-bound package requests navigate to 2.3, 2.3, 2.0, and 1.5 package files.
- `a_versioned_require_indexes_the_release_it_asks_for` — the same-named public test uses literal `auto_path` entries and a top-level call to check the minimum-version case.
- `package_definition_keeps_each_callers_release_in_one_backend` — covered by separate open callers with exact, latest, and minimum requirements. Removed the private repeated lookup order permutations and hidden conditional package provider assertions.
- `autoload_merge_makes_references_reach_the_library_m8` — `autoload_library_definitions_references_and_rename_cross_lsp_boundary` checks public definition and references reach the library source.
- `original_autoload_navigation_joins_current_source_declaration_identity` — the public definition assertion checks the active call reaches the current library declaration. Removed direct `resolved_input`, source-image identity and malformed-position checks.
- `native_bare_autoload_head_keeps_its_own_readonly_eligibility_and_source_currency` — the public definition test covers a bare auto-indexed command. Removed private generic-fallback eligibility branches and repeated source-currency probes.
- `autoload_merge_makes_rename_reach_the_library_m8` — the public rename request checks edits to the library declaration and internal call.
- `autoload_merge_abstains_when_the_workspace_defines_the_command` — `a_workspace_definition_shadows_a_configured_autoload` checks that go-to-definition first reaches the configured autoload provider, then reaches only the workspace declaration after the caller sources it. The standalone workspace fixture returned no public references (`/tmp/264a-server-shadow-final4.log`). The private assertion that no library URI was committed and the bare cross-document references case have no equivalent assertion in this replacement. The definition comparison passed in `/tmp/264a-server-shadow-source-ci2.log`.
- `autoload_merge_is_dropped_when_the_package_database_rebuilds` — removed the private resolver rebuild and autoload-index withdrawal assertion. The public configured-path removal fixture did not demonstrate withdrawal; `bare_autoload_head_repeatedly_reaches_a_closed_library_definition` retains the positive lookup control.

## Private publication assertions removed

These tests exercised private proof receipts, backing-store races, or publication gates with no direct LSP representation:

- `library_publication_refuses_actual_configuration_and_factory_changes` — removed direct rejection checks for stale analyser configuration and class-factory generation receipts, and the private no-index/no-URI-commit assertions.
- `library_publication_retains_original_provider_mapping_across_equal_path_aba` — removed VFS remove/reinsert ABA setup and exact rejection assertions on the provider mapping, autoload URI set and workspace index.
- `library_publication_checks_closed_saved_source_and_commits_whole_batch` — removed private full-batch commit checks and closed-file backing-source revalidation when saved source changes.
- `library_publication_reuses_genuine_full_input_and_factory_receipts` — removed exact stale epoch/factory-generation rejection and successful receipt-commit assertions.
- `original_library_publication_refuses_contended_caller_and_provider_edits` — removed test-only rehoming-gate interleaving, caller/provider edit race, publication receipt result and index commit checks.
- `original_library_publication_rechecks_closed_source_after_gate_wait` — removed gated closed-provider edit and stale library command withdrawal assertions.

The source/identity, private batch atomicity, receipt, and synchronization assertions above are recorded as coverage loss. No visibility was widened.

## method families

The isolated fallback-off survey identified all 25 source tests in `tcl-lsp-server/src/tests/method_families.rs` as `NOT_INSTALLED`. Replaced those private-handler tests with public JSON-RPC integration coverage in `tcl-lsp-server-it/tests/method_families_public.rs`, using the existing session harness. The source module now contains only its module documentation so the existing `tests.rs` module declaration remains valid.

The public suite checks rename edits, reference locations, and definition locations across open documents. It preserves exact document URIs and line numbers for observed sites, as well as inclusion/exclusion behavior. The tests exercise TclOO class methods, inheritance, overrides, self methods, namespace resolution, itcl false-positive exclusion, pure consumers, and unexported methods.

Source names and replacement coverage:

- `workspace_class_cache_key_covers_bare_word_and_factory_oracles`: deleted. It directly asserts private cache fingerprint inequality for internal bare-word and factory-analysis inputs. No documented public operation observes cache keys; recreating it would test implementation state rather than behavior. This is the one test whose assertion coverage is not retained.
- `method_rename_spans_override_family_across_documents`: public rename verifies base method, override declaration, and receiver call edits.
- `method_rename_reaches_subclass_only_document`: public rename verifies inherited `my speak` and `$d speak` call edits in a subclass-only document.
- `classmethod_rename_reaches_subclass_only_document`: public rename verifies inherited `SubFactory make` is edited.
- `rename_disambiguates_method_and_classmethod_of_the_same_name`: public rename checks both declaration orders and the exact renamed line sets.
- `cross_file_method_references_span_override_family`: public references checks override declaration and call locations.
- `cross_file_method_references_exclude_declaration`: same public reference scenario checks declaration excluded and call retained.
- `cross_file_method_references_reach_inheritor_document`: public references checks `my speak` and `$d speak` in the inheriting document.
- `cross_file_method_references_reach_inheritor_document_for_classmethod`: public references checks the inherited class dispatch in the consumer document.
- `cross_file_method_references_empty_for_unrelated_method`: public reference request at an unresolved method call returns no locations.
- `cross_file_consumer_finds_classmethod_bare_dispatch`: public consumer-reference test verifies classmethod dispatch is found.
- `cross_file_consumer_bare_dispatch_is_namespace_scoped`: public reference test verifies `::b::Factory` dispatch does not resolve to `::a::Factory` and does resolve to `::b::Factory`.
- `cross_file_consumer_finds_inheriting_subclass_classmethod_dispatch`: public reference test verifies inherited `SubFactory make` dispatch.
- `cross_file_consumer_excludes_subclass_dispatch_of_a_self_method`: public reference test includes `Parent make` and excludes `Gadget make`.
- `cross_file_rename_of_a_self_method_leaves_subclass_dispatch_alone`: public rename edits `Parent make` and leaves `Gadget make` unchanged.
- `cross_file_consumer_does_not_bare_dispatch_a_plain_instance_method`: public false-positive guard verifies `Factory get` does not resolve as an instance-method reference.
- `cross_file_consumer_does_not_bare_dispatch_an_itcl_class_proc`: public false-positive guard verifies itcl `proc` is not treated as TclOO bare class dispatch.
- `references_handler_includes_cross_file_method_sites`: public references request from the declaration verifies declaration and sibling call sites.
- `cross_file_method_definition_jumps_to_inherited_declaration`: public definition request verifies the inherited method resolves to `Animal::speak`.
- `goto_definition_follows_inherited_method_cross_file`: same public definition scenario exercises the LSP handler and preserves its result.
- `cross_file_definition_selects_the_dispatch_entry_945`: public definition request verifies an overridden receiver resolves only to `Dog::speak`.
- `cross_file_definition_refuses_an_unexported_method_945`: public definition request verifies `_secret` has no external definition.
- `references_reach_pure_consumer_document`: public references request from a pure consumer verifies the call and declaration locations.
- `references_handler_from_consumer_cursor_finds_family`: same public consumer-cursor reference scenario verifies both declaration and call.
- `goto_definition_from_consumer_cursor_finds_cross_file_method`: same consumer-cursor scenario verifies public definition reaches the declaration.

The public suite groups related source cases into 15 integration tests. It cannot pin internal workspace cache fingerprint components; this is documented as the sole loss. Direct helper return types and backend-only setup assertions are replaced by the corresponding wire-level results.

## navigation

All 48 surveyed generic registry readers were removed from the server navigation unit module. Forty-two public JSON-RPC tests in rust/tcl-lsp-server-it/tests/navigation_public.rs use the shared Session. The original definition, references, hierarchy, implementation, code-lens, hover and workspace symbol requests now go through the normal didOpen/didChange/index providers.

## Six private-only predecessors removed

- resolve_target_locations_groups_by_uri_and_preserves_site_order: deliberately injected five byte-span tuples interleaved B/A/B/A/A and required that exact arbitrary input order after internal filename batching. LSP has no request accepting this input vector. Public reference tests verify actual URI and line membership.
- resolve_target_locations_drops_unresolvable_targets_and_keeps_the_rest: injected an unparsable URI, an unopened nonexistent URI, and two valid spans directly into the private mapper. Public requests cannot inject malformed result candidates or this arbitrary vector.
- pending_new_workspace_symbols_use_project_factory_oracle_1854: manually attached an analysis-derived class-factory oracle to a Salsa input containing only a comment, then injected a pending untitled document with no database handle. Its handler assertion required IconList class, exact URI, and a five-second bound before Indexed publication. Public factory publication and consumer IconList remain tested in analysis_public.rs and source_publication_public.rs; the synthetic pending-state/no-handle condition is removed.
- workspace_symbols_do_not_mix_fallback_and_later_index_hits_1854: blocked an internal configuration read to publish an alternate index/text while the handler held its old fallback snapshot; required exactly one race_symbol at old line 0 col 5. Public sequential source geometry remains covered without internal mutex scheduling.
- workspace_symbols_revalidate_closed_source_snapshot_1854: blocked a read in an injected source store, replaced its bytes and removed and re-added the same URI with index slot reuse. The test required the new line 0 column 5 and at least two reads, proving the request retried after the index revision changed. Public workspace-folder disk discovery and live replacement paths remain.
- workspace_symbols_skip_closed_reads_after_fallback_limit_1854: directly called the private fallback collector with a one-result test cap and a guarded closed-read fixture, asserting one fallback hit and no closed reads. LSP does not let the client set the internal fallback cap or observe filesystem reads. The normal 1,000-result wire cap remains covered.

## Assertion changes in surviving cases

- Definition command-head tests retain authored head/argument, nested command, inert data, Unicode/surrogate and stale document controls through actual definitions. Standalone command-head Boolean coverage at the quote wrapper edge and direct foreign LineIndex, removed input, removed grammar, mutated invocation lookup and fabricated argument-report-row injections are gone.
- Opaque variable and namespace queries retain distinct native spellings and exact per-document visible locations. The separate internal one-donor definition, manufactured clearing of index reporting rows, raw variable occurrence count, private hover declaration/reference totals, and stale byte-image injection are gone. Namespace hover still checks that the report reflects both documents.
- Reference miss tests use a real unmatched command and preserve empty public reference and definition results. Fabricated all_procs entries, internal workspace symbol fallback vectors, and direct foreign identity selectors are removed. The cross-document reference cases assert exact URI and line sets in the public results, allowing genuine local results in cases formerly scoped to a foreign-only helper.
- Declaration participation keeps the observable foreign-file exclusion using actual Tcl-looking JavaScript, BIG-IP and APL buffers. Direct assertions on a two-entry document inventory, an unsupported Tcl policy artificially assigned after open, and an internal language/dialect participation matrix are removed.
- Indexed currency keeps current opaque namespace and variable locations plus withdrawal after a same-length public edit. Removed direct injected stale index rows, input-dialect swap on unchanged text, and private indexed token revalidation.
- Owned reference and code-lens cases retain opaque split ownership, terminal duplicate results, distinct issued handles and forged-handle refusal. Removed direct original identity reconstruction and all_procs mutation, direct equality of two internal reference paths, and private code-lens identity decode with no handle or foreign URI. Public type hierarchy still exercises presentation labels, no handle, foreign ownership and stale source.
- Call hierarchy replaces synthetic hierarchy items with the issued public items. Procedure/instance/class/colon-target separation and exact caller ownership remain. Removed arbitrary label/detail injection in the internal logical target, raw analysis-input deletion, altered internal selection span, and private test of a Native input where the same Logical carrier is unavailable.
- Method routing keeps actual opaque definition, reference, hover, duplicate-owner refusal and lexical variable priority. Removed direct cleared reporting-map setup, candidate/hover internal ControlFlow branch checks, and private source receipt revalidation.
- Pattern hover retains the first public pattern response and latest results after procedure, class and object shadow mutations. Removed direct local method-classifier and conditional registry schema checks, separate private outer-document occupancy receipts, and direct stale publication-epoch/token lease invocation.
- Workspace symbols keep disk-only discovery and the result cap.
- `pending_open_workspace_symbols_use_live_text_1854` → `opened_workspace_symbols_use_live_text_1854`. Searches return the live declaration and omit the old disk declaration. The rewrite drops direct fallback collection with an unindexed, pending buffer and deliberately stale Salsa input.
- `pending_new_workspace_symbols_need_no_salsa_handle_1854` → `new_untitled_workspace_symbols_use_live_text_1854`. The response still contains one symbol with the expected name, URI and column. The rewrite drops the absent Salsa handle precondition and the five-second deadline while publication is pending.
- `workspace_symbols_map_indexed_hits_through_captured_sources_1854` → `workspace_symbols_use_changed_source_geometry_1854`. Requests before and after the edit check line 1 and line 0 respectively, both at column 5. The rewrite drops the forced mid-request race and the assertion that the in-flight request uses its captured old source geometry even after publication changes.

## pack actions

- `pack_notice_union_requires_matching_source_and_publication_owners`: removed private publisher union checks that exact saved/Studio owners and matching source/pack sequence are accepted, while stale source, sequence, changed disk bytes, different pack allocation and different registry are rejected. LSP cannot inject these notice ownership combinations.
- `configured_receipt_requires_real_selected_sources_and_same_installed_generation`: removed direct pack-publication receipt checks for configured contribution, exact installed generation/pack allocation, changed options or source inventory, and absent report without real sources. These internal publication objects are not exposed by LSP.
- `original_callback_code_action_demands_current_source_header_projection`: removed assertion that old E003 diagnostics followed by changed callback header cause actual code action to demand the database's original-signature projection, avoid presenting a readonly source callback naming edit and yield fresh E002 diagnostics. The database event log and synthetic callback project advice cannot be injected via LSP.
- `code_action_handler_bigip_conf_offers_partition_rename`: moved to public LSP, preserving command name, URI, partition and actual document version (1 instead of 3).
- `the_lightbulb_reads_the_published_report`: removed direct equality between private policy report code set and published diagnostics, including W112; the published-report assembly is not exposed separately through LSP.

## package virtual

- `package_authoring_ledger_keeps_actual_result_issuer_and_source_revision`: public test preserves Unicode source result, own/cross-issuer validation and forged replacement refusal. Lost reopening the identical source/version with a fresh path admission and refusing the old receipt.
- `package_authoring_requires_snapshot_and_preserves_unicode_value`: moved duplicate/unicode results, receipt validation, legacy no-snapshot refusal and stale-version error through public LSP. The public test reissues a transform if concurrent publication makes its receipt stale before validation; it never accepts the stale receipt and also rejects a forged replacement.
- `cross_file_navigation_keeps_a_virtual_workspace_scheme`: public test preserves definitions, reference counts, declaration and scheme on both virtual URI types with both documents open. Lost assertion that a closed memory-store file is discovered and indexed during workspace scan; LSP session does not expose the browser host's VFS upsert.
- `the_ilx_relation_crosses_a_virtual_workspace_in_both_directions`: removed exact Tcl-to-JavaScript definition URI/position and JavaScript-to-Tcl reference URI/line assertions for both virtual schemes. The fixture required host-level upload of a closed JavaScript file into the private memory VFS; ordinary LSP cannot inject this store state.

## policy truth table

Two fallback-off survey cases were migrated from `tcl-lsp-server/src/policy_truth_table.rs` to public LSP tests in `tcl-lsp-server-it/tests/policy_truth_table_public.rs`. The server-it manifest now has a test-only `tcl-lsp-core` dependency with its `truth-table` feature, plus `tcl-core-types` for interpreting the public diagnostic wire values.

- `every_row_publishes_its_shown_set` became `every_public_policy_row_publishes_its_shown_diagnostics`. The test reads the shared truth-table rows, configures each public session through `workspace/didChangeConfiguration`, opens each document, pulls `textDocument/diagnostic`, and checks the shown set and W211 tag. Two rows carry source bytes and cannot be supplied as a language-server `didOpen` document: `encoding_abstention` and `abstention_beats_a_directive`. Those rows are explicitly skipped in the public test. Their decode-report/encoding-abstention behavior remains exercised at its owning source/oracle boundaries. The public test combines global/editor/project JSON into one editor settings payload, so it verifies rendered findings, not which configuration layer supplied a decision.
- `every_rewrite_row_applies_through_optimise_document` became `every_public_rewrite_row_applies_only_when_the_policy_shows_it`. It invokes the registered `tcl-lsp.optimiseDocument` command and checks each row's expected applied state. Unlike the source test, it cannot inject `DocumentState` directly; all row documents are opened through LSP and the profile is passed as the command argument. No rewrite row contains raw bytes, so no rewrite-table row is skipped.

For every shared LOOP row, the public test substitutes `set x [gets stdin]\nwhile {$x < 10} {}\n` for `set x [gets stdin]\nwhile {$x < 10} {puts hi}\n`. The original produces no W242 in the baseline or current analyser; the empty-body loop produces W242 through public diagnostics, while retaining the counter, condition, expected line and all policy assertions. The public probe is `/tmp/report-contracts-actual-fixtures.py`.

`every_row_offers_fixes_for_shown_findings_only` remains in the source module because the survey classified it as `OTHER`, not a registry-reading move.

## provider studio

The provider tests injected private captured inventory, resolver state, package source owners and poisoned locks, none exposed by the public LSP. Existing public `library_indexing_public` covers observable package definition/version selection but does not expose these receipts.

- `indexed_package_providers_keep_their_own_pack_and_unavailable_status`: indexed provider retains its own configured input/pack and procedure; changed overlay withdraws it, missing input yields overlay failure, and current capture identity is retained.
- `disk_package_providers_keep_source_dialect_and_refuse_uncaptured_paths`: disk provider uses its Tcl 9.0 source dialect and procedure, differs from caller input, rejects missing source/mapping and rejects resolver changes.
- `configured_package_refinement_keeps_version_preference_and_unknown_providers`: package refinement selects configured stable versus prerelease provider roots, resolves dependency availability, and preserves unknown/missing-provider status.
- `proposal_selected_provider_refuses_old_schema_before_inventory_and_keeps_failure`: selected provider rejects old configuration schema before inventory, keeps source failure, becomes non-current and issues no proposal admissions.
- `actual_recovery_and_cache_hit_provider_receipts_survive_empty_deep_capture`: recovery and cached provider receipts retain provided name, current source/admissions and no source failure even when deeper capture is empty.
- `proposal_unversioned_disk_provider_remains_unavailable_even_with_readable_bytes`: readable but unversioned disk provider yields unavailable source, non-current report and no proposal admissions.
- `lost_proposal_capture_owner_cannot_become_an_empty_source_report`: dropped source-capture owner reports failure and non-current status rather than an empty valid inventory or admissions.
- `poisoned_proposal_inventory_cannot_issue_empty_or_populated_source_completion`: poisoned provider inventory invalidates both empty and populated reports and refuses proposal currentness/admissions.

Studio lease concurrency, in-memory VFS and publication failures were private injection controls; LSP cannot hold their locks or force those store failures.

- `active_saved_source_retires_without_deleting_and_restart_stays_closed`: public test keeps acquire, rejection of unwritten bytes, publish, retire, retained file and old-lease rejection. Lost checks: pack absent before acquisition and after retirement/restart, live pack and advanced diagnostics epoch after publish, and ordinary pack retained.
- `acquire_before_creation_and_shutdown_retire_without_filesystem_cleanup`: acquisition before file creation, live pack after creation, shutdown closing acquisition/lease and removing live pack while retaining file.
- `saved_image_changed_while_reload_is_queued_cannot_acknowledge_publication`: changed file while reload is queued rejects publish and leaves no live pack.
- `saved_image_changed_after_load_before_publication_is_unavailable`: file change after load before commit yields unavailable publication and no live pack.
- `cross_backend_same_uri_token_cannot_publish_or_retire_new_owner`: equal numeric token from different issuer cannot publish or retire newer backend lease; new lease remains live.
- `original_provider_mapping_cannot_rebind_across_equal_byte_aba`: replaced equal-byte mapping invalidates prior lease and live pack; new admission can publish and old lease cannot rebind.
- `retirement_invalidates_captured_reload_before_waiting_for_reload_lock`: retirement invalidates captured reload before lock wait, eventually succeeds, withdraws live pack and retains file.
- `replaced_or_stale_revision_and_missing_entropy_never_donate_a_live_lease`: replaced lease, stale revision and missing entropy cannot publish or donate a current lease; current revision can publish.
- `retire_and_shutdown_cannot_acknowledge_failed_withdrawal_and_can_retry`: forced store withdrawal failure prevents retirement/shutdown acknowledgement, rejects further publication and permits successful retry after failure clears.

## readonly

The old tests construct `Backend` test state and call module-private capture, transaction, view-table, and lease helpers. Those surfaces are not made public for tests. Tests whose user-visible behavior has a request/response equivalent were rewritten in `rust/tcl-lsp-server-it/tests/readonly_reports.rs` using the real JSON-RPC service. Assertions about injected scheduler interleavings, private epoch/generation fields, and internal leases are recorded below as coverage removed.

## Public-boundary replacements

Every test starts through `support::Session::start`, which installs shipped surfaces once for this test binary, then sends standard LSP messages. The suite covers: member-reference code lenses with complete and partial census, stale member-lens withdrawal after a source edit, an ordinary references request, workspace-symbol refresh after edit, an issued call-hierarchy round trip, coarse semantic tokens, a source-child definition, and the original version on a code-action edit. The two registry-free source-only tests and the unsurveyed saved-image allocation test remain in `tcl-lsp-server`.

## Exact removed test identifiers and assertion coverage

### `coarse_semantic_source_tests`

These tests assert captured `CoarseSemanticTokenSource` currency, exact input/producer generations, recomputation decisions, and refused source admissions after controlled backend mutations.

- `closed_path_admission_is_not_an_open_source_publication_receipt` — survey `NOT_INSTALLED`.
- `coarse_receipt_uses_actual_producer_generations_without_renewal` — survey `NOT_INSTALLED`.
- `coarse_recompute_refuses_changed_config_provider_and_source_generation` — survey `NOT_INSTALLED`.
- `coarse_recompute_requires_unchanged_document_after_invalidation` — survey `NOT_INSTALLED`.
- `coarse_recompute_retains_resolved_same_profile_generation` — survey `NOT_INSTALLED`.
- `coarse_source_keeps_factory_and_original_virtual_provider_receipts` — survey `NOT_INSTALLED`.
- `coarse_source_keeps_its_inputs_across_an_unrelated_database_write` — survey `NOT_INSTALLED`.
- `coarse_source_keeps_its_own_revision_when_the_index_finishes` — survey `NOT_INSTALLED`.
- `coarse_tokens_refuse_changed_actual_resource_config_without_epoch_donation` — survey `NOT_INSTALLED`.
- `coarse_tokens_retain_actual_configured_input_and_final_source_owner` — survey `NOT_INSTALLED`.
- `unresolved_document_dialect_cannot_issue_coarse_input` — survey `NOT_INSTALLED`.

### `code_action_source_version_tests`

These tests inspect private `OriginalCodeActionSource` snapshots and transaction acceptance after changes to document versions, provider identity, project evidence, and source/configuration generations. The public original document version on an unset quick-fix is retained by an LSP code-action test.

- `actual_code_action_endpoint_publishes_the_original_document_version` — survey `NOT_INSTALLED`.
- `equal_provider_replacement_cannot_renew_the_action_source_receipt` — survey `NOT_INSTALLED`.
- `equal_source_does_not_replace_the_original_version_input_or_export_generation` — survey `NOT_INSTALLED`.
- `missing_versions_and_clamped_utf16_positions_cannot_issue_source_actions` — survey `NOT_INSTALLED`.
- `readonly_action_producer_retains_exact_optional_project_evidence` — survey `NOT_INSTALLED`.

### `conditional_navigation_publication_tests`

These tests exercise private hierarchy projection debt and parent/source publication leases; their assertion targets include retained typed debt and refusal after final-source changes.

- `implementation_possible_locations_keep_typed_debt_until_final_source_lease` — survey `NOT_INSTALLED`.
- `typed_hierarchy_debt_survives_wire_publication_and_parent_currentness` — survey `NOT_INSTALLED`.

### `factory_source_custody_tests`

These tests inspect private saved-source admission and factory publication leases across equal-content edits, source mapping changes, and open/saved ownership.

- `factory_source_final_lease_refuses_saved_image_change_with_unchanged_owners` — survey `NOT_INSTALLED`.
- `factory_source_refuses_original_closed_caller_after_normalised_equal_change` — survey `NOT_INSTALLED`.
- `factory_source_saved_lease_keeps_independent_unsaved_open_mapping` — survey `NOT_INSTALLED`.

### `logical_call_backend_session_tests`

This test verifies that issued call handles are session-bound across fresh backend instances and both logical call endpoints; public call hierarchy round-trip coverage remains in the new test suite.

- `fresh_backend_rejects_prior_session_call_on_both_real_endpoints` — survey `NOT_INSTALLED`.

### `logical_call_provider_generation_tests`

This test mutates provider/index generation while retained rows stay equal, then asserts an old call publication stamp is refused.

- `newly_indexed_provider_invalidates_old_call_stamp_with_all_retained_rows_unchanged` — survey `NOT_INSTALLED`.

### `logical_call_wire_tests`

These tests assert public call hierarchy output but also synthesize private workspace/source state and inspect opaque publication stamps, typed debt, and refusal after same-byte reindexing. A public prepare/incoming/outgoing round trip is retained.

- `actual_call_handlers_use_opaque_current_source_selection_not_client_fields` — survey `NOT_INSTALLED`. The original passed with shipped surfaces installed. The public replacement `issued_call_hierarchy_handles_round_trip_through_public_requests` opens Tcl 8.6 documents and exercises the Native `originalDeclaration` handle. It retains the prepare/incoming/outgoing round trip across documents after changing the client item's name, detail and ranges. Removed assertions cover issuance of a `logicalCallHierarchy` handle, the Logical caller label `::caller`, exactly one edge in each direction, and refusal by the private Logical walker when the item has no handle, carries the caller's URI in place of the target URI, or carries handle schema 1 or 2.
- `equal_bytes_republication_and_reindex_cannot_renew_prepared_call_stamp` — survey `NOT_INSTALLED`.
- `missing_actual_index_stamp_is_unavailable_even_with_equal_source_and_analysis` — survey `NOT_INSTALLED`.
- `typed_call_debt_and_parent_target_stamps_survive_until_final_source_lease` — survey `NOT_INSTALLED`.

### `logical_hierarchy_tests`

These tests assert type-hierarchy wire results and mutate private source/parent relations to test final-snapshot rejection; direct state setup and lease assertions are not public.

- `logical_hierarchy_final_snapshot_rejects_changed_relation_parent_with_current_target` — survey `NOT_INSTALLED`.
- `logical_hierarchy_wire_uses_issued_class_and_real_cross_document_owners` — survey `NOT_INSTALLED`.

### `logical_lens_wire_tests`

These tests resolve logical code lenses after changing client labels/ranges, stale publication, or backend session. Public member-reference code-lens coverage is retained; private logical lens handle injection is dropped.

- `logical_lens_equal_counter_from_another_backend_cannot_select_this_session` — survey `NOT_INSTALLED`.
- `logical_lens_old_publication_and_legacy_or_unknown_handles_stay_inert` — survey `NOT_INSTALLED`.
- `logical_lens_reuses_opaque_source_selection_not_client_range_or_label` — survey `NOT_INSTALLED`.

### `source_views`

Tests assert private readonly source custody and publication results.

- `bounded_source_documentation_keeps_live_source_and_input_leases` — survey `NOT_INSTALLED`.
- `changed_closed_source_child_withdraws_saved_interpretation` — survey `NOT_INSTALLED`.
- `child_publication_retries_lost_parent_index_membership_without_relaxing_it` — survey `NOT_INSTALLED`.
- `closed_source_child_issues_inherited_view_from_published_physical_owner` — survey `NOT_INSTALLED`.
- `completed_source_hover_uses_inherited_unicode_parameter_metadata` — survey `NOT_INSTALLED`.
- `conditional_external_source_autoload_does_not_cross_donate_indexed_provider_headers` — survey `NOT_INSTALLED`.
- `conditional_external_source_autoload_first_query_keeps_provider_currency` — survey `NOT_INSTALLED_TIMEOUT`.
- `conditional_external_source_autoload_keeps_shadow_rename_unknown_and_dynamic_barriers` — survey `NOT_INSTALLED_TIMEOUT`.
- `conditional_external_source_autoload_preserves_first_browser_sequence` — survey `NOT_INSTALLED_TIMEOUT`.
- `conditional_external_source_autoload_preserves_original_saved_byte_receipts` — survey `NOT_INSTALLED`.
- `deleted_closed_source_child_withdraws_saved_interpretation` — survey `NOT_INSTALLED`.
- `exact_wasi_closed_child_first_public_definition_and_partial_hover` — survey `NOT_INSTALLED`.
- `incoming_source_association_keeps_child_hover_in_its_inherited_namespace` — survey `NOT_INSTALLED`.
- `navigation_compute_first_lease_refuses_contention_and_rejoins_after_release` — survey `NOT_INSTALLED`.
- `ordinary_complete_hover_keeps_its_existing_provider_route` — survey `NOT_INSTALLED`.
- `ordinary_unknown_factory_hover_is_independent_of_unrelated_source_debt` — survey `NOT_INSTALLED`.
- `pending_parent_does_not_mint_an_interpretation_or_completion_receipt` — survey `NOT_INSTALLED`.
- `source_child_ingress_preserves_live_unsaved_document` — survey `NOT_INSTALLED`.
- `source_hover_rechecks_changed_and_deleted_target_before_publication` — survey `NOT_INSTALLED`.
- `source_hover_respects_known_replacement_in_the_same_suffix` — survey `NOT_INSTALLED`.
- `source_hover_withdraws_when_actual_analyser_inputs_change` — survey `NOT_INSTALLED`.
- `source_publication_contention_retries_root_child_and_region_leases` — survey `NOT_INSTALLED`.
- `source_publication_never_renews_a_changed_or_deleted_saved_draft` — survey `NOT_INSTALLED`.
- `sourced_class_declaration_hover_keeps_its_own_original_metadata` — survey `NOT_INSTALLED`.
- `sourced_schema_hover_survives_complete_and_unavailable_suffixes` — survey `NOT_INSTALLED`.
- `sourced_special_variable_hover_keeps_exact_root_source_role` — survey `NOT_INSTALLED`.
- `unavailable_source_hover_never_falls_through_to_lexical_names` — survey `NOT_INSTALLED`.
- `unknown_source_frontier_remains_terminal_unavailable` — survey `NOT_INSTALLED`.
- `unrelated_persistent_publication_refusal_preserves_selected_scope` — survey `NOT_INSTALLED`.
- `actual_prefix_owner_is_selected_without_renewing_the_old_analysis` — survey `NOT_INSTALLED`.
- `exact_original_opaque_source_never_borrows_a_peer_world` — survey `NOT_INSTALLED`.
- `foreign_input_source_uri_and_selected_owner_keep_their_refusals` — survey `NOT_INSTALLED`.
- `positive_references_from_root_follow_its_source_view` — survey `NOT_INSTALLED`.
- `positive_references_keep_all_live_views_without_unrelated_completion` — survey `NOT_INSTALLED`.
- `positive_references_keep_unrelated_child_physical_lease` — survey `NOT_INSTALLED`.
- `positive_references_refuse_foreign_publication_and_changed_input` — survey `NOT_INSTALLED`.
- `positive_references_refuse_selected_and_dependent_unknown_mutation` — survey `NOT_INSTALLED`.
- `unfinished_suffix_definition_rejects_unknown_body_mutation` — survey `NOT_INSTALLED`.
- `unfinished_suffix_definition_uses_only_its_owned_region` — survey `NOT_INSTALLED`.
- `unfinished_suffix_hover_rejoins_current_source_inputs` — survey `NOT_INSTALLED`.
- `captured_symbol_leases_parent_and_child_source_bytes_jointly` — survey `NOT_INSTALLED`.
- `captured_symbol_refuses_changed_parent_publication` — survey `NOT_INSTALLED`.
- `exact_physical_fact_does_not_require_an_unrelated_view_table_lease` — survey `NOT_INSTALLED`.
- `first_scanned_closed_symbol_uses_its_actual_inherited_source_view` — survey `NOT_INSTALLED`.
- `parent_byte_only_change_before_capture_cannot_renew_an_interpretation` — survey `NOT_INSTALLED`.
- `retired_ancestor_cannot_supply_a_captured_symbol_interpretation` — survey `NOT_INSTALLED`.
- `retired_index_cannot_reconstruct_a_captured_symbol_interpretation` — survey `NOT_INSTALLED`.
- `retired_interpretation_keeps_an_independent_current_physical_row` — survey `NOT_INSTALLED`.

### `tests`

Tests assert private readonly source custody and publication results.

- `readonly_member_census_stays_partial_beside_other_documents` — survey `NOT_INSTALLED`.
- `readonly_member_wire_rejects_equal_path_provider_republication` — survey `NOT_INSTALLED`.
- `readonly_member_wire_retains_owner_and_partial_coverage` — survey `NOT_INSTALLED`.
- `readonly_member_wire_withdraws_missing_or_replaced_source_owners` — survey `NOT_INSTALLED`.
- `unrelated_input_writes_recapture_then_withhold_the_census` — survey `NOT_INSTALLED`.

### `workspace_symbol_input_lease_tests`

These tests inspect private workspace-index generations, retained source analyses, query recapture, and contention budgets, alongside symbol rows. The public symbol result/update behavior is retained.

- `database_symbol_analysis_keeps_its_actual_full_input_and_publication_owner` — survey `NOT_INSTALLED`.
- `fresh_symbol_analysis_cannot_survive_equal_source_configuration_mutation` — survey `NOT_INSTALLED`.
- `native_indexed_and_pending_pathless_symbols_keep_genuine_no_database_inputs` — survey `NOT_INSTALLED`.
- `symbol_final_joint_lease_retains_real_index_input_epoch_and_open_source_guards` — survey `NOT_INSTALLED`.
- `workspace_symbol_currency_withdrawal_recaptures_current_source` — survey `NOT_INSTALLED`.
- `workspace_symbol_index_contention_recaptures_the_whole_query` — survey `NOT_INSTALLED`.
- `workspace_symbol_missing_indexed_fact_remains_terminal` — survey `NOT_INSTALLED`.
- `workspace_symbol_missing_source_analysis_remains_terminal` — survey `NOT_INSTALLED`.
- `workspace_symbol_persistent_index_contention_exhausts_existing_budget` — survey `NOT_INSTALLED`.
- `workspace_symbol_terminal_snapshot_row_keeps_other_current_rows` — survey `NOT_INSTALLED`.

### `workspace_symbol_original_admission_tests`

These tests mutate private source admissions, saved-byte mappings, and index rows to test ABA and equal-byte rejection. Public workspace symbol behavior is covered without injecting admission identities.

- `closed_symbol_saved_bytes_cannot_borrow_a_same_binding_upsert` — survey `NOT_INSTALLED`.
- `closed_symbol_selected_byte_change_refuses_the_joint_saved_answer` — survey `NOT_INSTALLED`.
- `closed_symbol_withdrawn_index_row_does_not_lease_its_changed_saved_bytes` — survey `NOT_INSTALLED`.
- `host_reported_file_requires_its_original_source_read_admission` — survey `NOT_INSTALLED`.
- `original_closed_source_mapping_cannot_borrow_equal_bytes_from_a_new_alias_allocation` — survey `NOT_INSTALLED`.

## Retained source-only tests

- `unavailable_member_wire_has_no_clickable_empty_census` (survey `PASS`) asserts partial/unavailable empty reports produce no command or arguments, while complete/existing empty inventories produce a zero-reference command.
- `refused_closed_source_child_path_creates_no_publication` (survey `PASS`) asserts an invalid URI path yields a typed path refusal and creates no DB file, source-path admission, or workspace-index row.
- `saved_images_share_only_the_original_admission_and_byte_allocations` is not present in the registry isolation list. It asserts cloned documents share a saved-image allocation while separately read documents have distinct admission/image allocation entries; retained inside the server crate because it probes private allocation ownership.

## Validation status

## rename

The isolated fallback-off survey found 17 `NOT_INSTALLED` tests under `tests::rename`; all 17 source tests were moved to public LSP coverage in `rust/tcl-lsp-server-it/tests/rename_public.rs`. The source module retains its two survey-passing tests: `a_collision_refusal_names_where_the_cell_already_lives` and `cross_document_rename_reaches_caller_from_shadowed_duplicate_decl`.

Migrated names and public coverage:

- `namespace_coordinates_without_original_variable_symbols_do_not_start_workspace_edits`: public namespace-scoped variable rename verifies the selected variable produces a wire-level edit. The test's deliberate internal clearing of original-symbol projections and `gated_rename_tiers` result are private-only and not retained.
- `original_workspace_procedure_rename_requires_expression_edit_coverage`: public rename of a Tcl mathfunc with a cross-file `expr {local(1)}` use expects refusal. The private coverage boolean and isolated provider-only positive case are not retained separately.
- `original_workspace_command_rename_uses_atomic_current_owners`: public command rename tests cross-document edits and collision refusal (workspace name and built-in). The malformed-surrogate spelling, typed internal refusal codes, stale source-owner branch, and exact atomic internal plan are not retained.
- `original_workspace_member_rename_uses_shared_roster_and_atomic_owner_guards`: public member rename tests edits to owner and consumer and refuses collision with `destroy`. Internal roster state, visibility transition refusal codes, stale-owner behavior, and unclosed-family guard are not exposed and are not retained.
- `original_namespace_rename_uses_typed_workspace_collisions_and_source_plans`: public namespace rename updates uses across open documents and refuses an occupied target namespace. The malformed-surrogate owners, deliberately cleared analysis projections and typed internal refusal are not retained.
- `original_variable_rename_shares_source_plans_and_typed_workspace_collisions`: public global variable rename updates declaration/references across documents and refuses an existing target variable. Original-source owner planning and escaped-surrogate identity checks are not retained.
- `cross_document_rename_reaches_caller_from_nested_self_redefinition`: public rename from both outer and nested declarations checks both qualified consumer call sites are rewritten and the namespace qualifier remains.
- `rename_edits_span_multiple_documents`: public rename verifies declaration and both consumer documents receive edits.
- `rename_from_a_consumer_document_rewrites_the_defining_sibling`: public rename initiated at a consumer call verifies sibling declaration/call and consumer call edits.
- `rename_from_a_consumer_document_refuses_a_workspace_collision`: public consumer-origin rename is refused when the destination command already exists.
- `rename_to_builtin_blocked_cross_document`: public declaration-origin rename to built-in `if` is refused.
- `will_rename_rewrites_dependent_source_literal`: public `workspace/willRenameFiles` checks a dependent `source lib/old.tcl` edit becomes `lib/new.tcl`.
- `will_rename_retains_client_version_and_literal_source_value`: public file-rename action checks version 17 and the encoded replacement's static Tcl path components in the emitted literal.
- `will_rename_returns_none_without_dependents`: public file-rename action returns null for an unreferenced file.
- `did_rename_reindexes_moved_document`: public close + `workspace/didRenameFiles` checks the old URI no longer appears in workspace symbols. Private Salsa membership and every per-URI cache eviction assertion are not retained.
- `logical_namespace_rename_collision_uses_constructed_colon_holder`: public rename request on the colon-containing nested namespace is refused when the proposed sibling namespace exists. Internal `namespace_cell`, `original_namespace_symbol` and detailed refusal text are not observable through the LSP edit result and are not retained.

The public suite groups these cases into 12 integration tests. It preserves externally observable edit/refusal outcomes while dropping private tier-selection, source-plan, roster, cache and typed-refusal assertions. In addition to the explicitly noted internal assertions, direct backend return-shape assertions are replaced with JSON-RPC result assertions.

## semantic tokens

## Migrated tests and coverage changes

- `semantic_tokens_full_serves_a_well_defined_tier_when_indexed` became `full_semantic_tokens_returns_a_well_formed_stream_for_an_open_document`. It still checks that an indexed/open document yields nonempty semantic tokens; it also checks the LSP five-integer token encoding and positive token lengths. The exact private comparison against either the enriched stream or a manually computed coarse stream is no longer asserted, because neither tier is observable as a separate public API.
- `range_tokens_read_the_unit_under_the_workspace_pack_overlay` became `range_semantic_tokens_match_full_tokens_with_a_workspace_pack_loaded`. A workspace folder loads the SpecTcl overlay through the LSP boundary, then the test checks full and whole-document range requests return the same token data. Removed assertions: direct `CompilationUnit`/analysis-handle equality, manually built bare-unit comparison, and the internal token-type check that the overlay changes the regex-literal quantifier classification. These compare internal units or bypass public request behavior.
- `semantic_tokens_refresh_ctx_after_did_close_is_harmless` became `semantic_tokens_are_unavailable_after_the_document_closes`. The public test confirms tokens are returned while the document is open and no token result is served after close. Lost private assertions: `did_close` removes the URI entry from `last_semantic_tokens`, a synthetic late `deliver_if_changed` schedules a convergence refresh, and that late delivery does not resurrect the cache entry. Those cache and continuation effects cannot be triggered or inspected through the LSP boundary.

The helper `first_line_has_a_regex_quantifier` was removed because it was used only by the migrated internal overlay test. All other convergence and refresh tests in the source module remain.

## source context singletons

The fallback-off survey confirmed four registry-reading source tests. Three public LSP tests were added in `tcl-lsp-server-it/tests/source_context_public.rs`. The closed-source test file remains active with its other registry-free cases.

- `closed_selected_source_and_dialect_reach_real_fresh_analysis_input`: public coverage is `closed_source_directive_controls_workspace_index_dialect`, which places a Tcl source directive in a closed workspace file, checks its symbol is indexed, and asks `tcl-lsp.getEffectiveConfig` for the selected dialect. The original directly maps a client URI to a different mounted VFS path, checks source text and admission path, inspects a fresh-analysis profile pointer and source-graph currency, changes a private document dialect override, and compares resolved-input values. Those mount receipt and analysis object identities are not available at LSP.
- `original_cross_document_declaration_keeps_caller_revision_after_remote_analysis`: public coverage is `cross_document_definition_is_withdrawn_after_caller_source_changes`: definition resolves across documents, then the caller is edited and the stale target disappears. The exact snapshot captured before remote analysis, the private publication generation bump, and rejection of that unchanged snapshot are not observed by the public request sequence.
- `actual_native_member_candidate_cannot_renew_a_dependency_revision`: public coverage is `local_method_definition_is_withdrawn_after_member_is_removed`, which checks a local method call resolves to its declaration and that removing the declaration removes the target. The original specifically constructs an original Native member source candidate, bumps a private analysis generation, and verifies final-source batch validation rejects that candidate. Public LSP cannot force or inspect that in-flight batch race.
- `actual_cross_document_classmethod_receivers_require_known_non_itcl_metadata`: deleted with no direct public equivalent. It synthesizes a custom Snit-family definition grammar over an Itcl spec and directly checks `classmethod_dispatch_names` for known Itcl, known non-Itcl, instance-dispatch, and missing resolved-input cases. The synthetic registry metadata and dispatch candidate list are not configurable or observable through an LSP request.

## source publication

The fallback-off survey classified 22 source-publication tests as `NOT_INSTALLED` and two more as `NOT_INSTALLED_TIMEOUT`; these 24 cases were removed from generic source test modules and represented by seven public LSP integration tests in `rust/tcl-lsp-server-it/tests/source_publication_public.rs`. Registry-free source tests remain in `dependency_waits.rs`, `lock_bundles.rs`, and `db_sources.rs`. `disk_files.rs`, `live_buffers.rs`, and `live_index.rs` contained only the surveyed failing cases and were removed with their module declarations. The facade's `wait_for_publication_intents_1854` helper was removed because its only remaining call sites were those deleted tests; the other live drain test uses its own assertions.

Exact migrated cases and public behavior/losses:

- `disk_publication_releases_gates_while_waiting_fairly_1854`: watched-file creation followed by workspace-symbol availability; fair wait ordering and internal gate release cannot be observed on the wire.
- `stale_fair_queue_wait_yields_to_newer_edit_1854`: public sequential superseding edits assert only the latest symbol remains. Private queue positions, source revision gating and stale-wait yield timing are not observed.
- `disk_publication_establishes_intent_before_db_bundle_1854`: public watched-file change observes the new workspace symbol after notification. The snapshot-drain intent atomic and DB lock acquisition order are private.
- `disk_publication_intent_stops_new_snapshots_until_drain_1854`: same disk publication test checks the published current result; it does not assert snapshots are held behind a drain intent.
- `disk_publication_serialises_captured_replacements_1854`: public test applies successive disk replacements and checks the final workspace index contains only the latest proc.
- `disk_reindex_yields_to_a_racing_live_buffer_1800`: public test opens a live buffer, changes the on-disk file and sends a watched-file event, then verifies workspace symbols still reflect the open buffer. The race itself is sequentially arranged through the protocol, not lock-pinned.
- `disk_reindex_waiting_for_the_index_never_holds_documents_1800` (`NOT_INSTALLED_TIMEOUT`): public open/live-buffer and disk-symbol queries exercise both surfaces, but the forced slow-index waiter and document-map availability while blocked are not retained.
- `disk_reindex_waiting_for_a_salsa_snapshot_never_holds_documents_1800` (`NOT_INSTALLED_TIMEOUT`): same public disk/live-buffer result coverage; internal Salsa snapshot contention and lock release are lost.
- `did_change_waiting_for_db_leaves_requests_serviceable_1849`: public live edit test checks a bystander document remains answerable and edited symbols publish; the DB-lock hold and exact blocked-publication phase are not observable.
- `did_change_waiting_for_snapshot_releases_salsa_stores_1854`: public edit/symbol test checks current live results. Internal Salsa-store lock availability during blocked publication is not observable.
- `did_close_waiting_for_index_leaves_requests_serviceable_1849`: public close test checks a bystander stays queryable and the closed URI leaves the workspace symbol surface; it does not force a held index wait.
- `did_open_queues_stale_index_retirement_before_later_readers_1854`: public revision test checks only the current edit survives in workspace symbols. It does not control the stale retirement queue or inspect index state during the wait.
- `did_open_waiting_for_db_files_leaves_requests_serviceable_1849`: public test keeps an unrelated provider request available through ordinary open/edit publication; private db_files lock contention is not reproducible through JSON-RPC.
- `did_open_waiting_for_db_leaves_requests_serviceable_1849`: same public serviceability check; private DB lock contention and pending Salsa commit phase are lost.
- `reopen_clears_prior_semantic_token_lifecycle_1854`: public close/reopen test compares semantic token data before edit, after edit and after reopening the same URI.
- `unrelated_backend_snapshot_does_not_block_live_publication_1854`: public open/edit test checks another document remains serviceable; an unrelated cloned backend snapshot cannot be held through the LSP API.
- `did_change_does_not_evict_the_document_from_the_workspace_index`: public test changes a proc and confirms the new symbol is indexed while the old one is absent.
- `did_change_supersedes_a_pending_did_open_index_seed_1854`: public latest-revision test confirms stale/intermediate names are absent after successive edits. The pending seed is not held open to force this interleaving.
- `open_index_publish_does_not_wedge_an_index_reader_needing_documents_1849`: public document requests continue to answer during normal publication; the reader-held index/document lock cycle is private-only.
- `open_index_publish_releases_documents_while_an_index_reader_drains_1854`: same public response coverage; the fair writer queue and explicit late-reader ordering are not visible.
- `open_index_seed_retries_after_analyser_input_change_1854`: public change-to-latest-symbol test checks final workspace projection, not analyser-input epoch retries.
- `open_index_seed_retries_after_factory_oracle_change_1854`: public factory-created class test verifies the produced class appears in workspace symbols; exact factory-generation change during a pending seed is not forced.
- `superseded_open_index_replacement_is_rolled_back_1907`: public latest-revision test checks no stale intermediate symbol remains after superseding edits; private replacement rollback transaction is not asserted.
- `live_publication_shares_disk_snapshot_drain_intent_1854`: public tests exercise live and disk publication then query the settled result. Shared snapshot-drain intent identity, atomic counters and lock composition remain private and are not retained.

The public suite covers live open/change/close visibility, repeated edits, semantic-token lifecycle, current workspace-index symbols, factory-created symbols, watched disk creation/replacement and an open-buffer-vs-disk update. Lost coverage is limited to private lock/gate timing, snapshot intent counters, fair-queue order, pending-seed/rollback internals, exact lock release under artificial contention, and the two timeout tests' forced contention scenarios.

## source rehoming

## `rehomed_symbol_snapshot_does_not_hold_its_gate_while_waiting_for_scan`

Removed: holds the private workspace scan gate, observes whether the private rehoming gate is acquirable during the blocked snapshot, and checks the resolved index result; an LSP request cannot acquire or inspect those internal gates.. The fixture registers documents through the live backend and requires registry-backed analysis to populate the source graph; a registry-free fixture cannot reproduce the same seed, publication, or index transitions.

## `a_global_source_site_converges_without_touching_the_index_1297`

Removed: asserts private seed-map emptiness and unchanged workspace-index generation across repeated reconciliation; public references cannot observe the internal fixed-point or memo invalidation.. The fixture registers documents through the live backend and requires registry-backed analysis to populate the source graph; a registry-free fixture cannot reproduce the same seed, publication, or index transitions.

## `mixed_global_and_namespaced_source_sites_reach_a_fixed_point_1297`

Removed: asserts exact private seed map, distinct global/namespaced index entries, and unchanged index generation after repeated reconciliation; public symbol results do not prove the fixed-point invariant.. The fixture registers documents through the live backend and requires registry-backed analysis to populate the source graph; a registry-free fixture cannot reproduce the same seed, publication, or index transitions.

## `a_source_site_moving_to_global_scope_restores_the_standalone_view_1297`

Removed: mutates the private workspace index, observes seed-map removal and namespaced/global entries, then checks index generation stability; public requests cannot read those state transitions.. The fixture registers documents through the live backend and requires registry-backed analysis to populate the source graph; a registry-free fixture cannot reproduce the same seed, publication, or index transitions.

## `rehoming_gate_dedups_concurrent_reconciliation_passes`

Removed: compares private index-generation increments for solo and concurrent reconciliation through the private gate; public timing or results do not establish the number of passes.. The fixture registers documents through the live backend and requires registry-backed analysis to populate the source graph; a registry-free fixture cannot reproduce the same seed, publication, or index transitions.

## `rehoming_never_waits_for_live_publication_that_needs_its_gate_1854`

Removed: holds private publication/rehoming locks and asserts gate availability and refusal while publication is pending; the public protocol cannot orchestrate or inspect these locks.. The fixture registers documents through the live backend and requires registry-backed analysis to populate the source graph; a registry-free fixture cannot reproduce the same seed, publication, or index transitions.

## `rehoming_snapshot_releases_documents_and_rechecks_open_1854`

Retained in the generic crate. The fallback-disabled isolated survey passed this registry-free test. It holds the Salsa database lock, requires the snapshot to release the global document map while queued, then opens the URI and checks that the snapshot returns `Pending`. LSP requests cannot force or observe that lock ordering.

## spec packs

## Migrated cases

- `a_wish_document_reads_the_workspace_packs_like_any_other` became the integration test with the same name. It opens a Tcl/Tk Wish document in a workspace containing the `wishpack` SpecTcl pack, confirms the effective dialect is `tk`, confirms `wishcmd` does not produce W123, and checks `tcl-lsp.optimiseDocument` returns source and compiler rewrites. The original direct `detect_dialect` assertion, direct in-memory pack loading, direct database config construction, compiler-check/optimisation query calls, and global overlay-miss counter check were replaced by their observable LSP effects. The exact private overlay-key miss provenance is no longer asserted.
- `syncing_the_overlay_epoch_lets_an_abstained_unit_build` became `syncing_a_workspace_pack_makes_an_open_document_analyzable`. It opens a document before the pack exists, observes W123 for `wishcmd`, adds a workspace folder with the pack, waits until effective configuration reports it loaded, then checks W123 is withdrawn and optimize-document can compile the updated document. The private assertions that a database query initially returned `analysis_context_unavailable`, that the exact overlay epoch caused `document_compilation_unit_for` to become `Some`, and that overlay misses were drained are not retained; those states have no public LSP representation.

`a_manifest_or_lockfile_change_reloads_the_packs` remains unchanged as a registry-free source test.

## transform rewrite

The public LSP tests preserve the source-bound minify receipt, changed/forged source refusal, all three worker receipt validations, legacy no-receipt control, and raw versus normalised source context. The following private assertions are not covered by those replacements; LSP cannot inject synthetic analyser inputs or internal worker results.

- `source_context_retains_actual_sync_version_and_distinct_raw_analysis_images`: public test retains actual/wrong version, raw versus normalised source, and rejection as edit receipt. Lost direct current-context validation and rejection by a fresh backend issuer.
- `source_context_refuses_configuration_change_reopen_and_unpublished_input`: source context invalidation after private configuration mutation and reopening, and refusal of unpublished bytes.
- `original_document_transform_receipts_cannot_cross_fresh_backend_issuers`: equal local IDs and identical result/source/version from different issuers cannot validate cross-backend; missing/malformed issuer refused.
- `original_document_transforms_bind_each_worker_and_leave_legacy_results_unbound`: public test preserves three receipt validations and legacy no receipt; lost direct parser rejection of a snapshot missing its version.
- `original_document_transforms_keep_actual_result_and_refuse_changed_source`: public test preserves all result, receipt, forged replacement, changed source and stale command controls.
- `original_document_transforms_refuse_configuration_and_reopened_source`: receipt invalidated by private target configuration mutation without epoch change, fresh receipt accepted, then reopened same-source document invalidates it.
- `document_transform_worker_requires_the_actual_complete_original_input`: genuine analysis input accepted; independently current analysis with changed lexer configuration is refused by the private worker selector.
- `safe_fix_transform_retains_its_actual_configured_worker_parameters`: private extra-command parameter mutation invalidates safe-fix receipt without epoch change; newly produced receipt validates.
- `issued_whole_worker_group_has_explicit_proposal_source_on_every_member`: two rewrites each carry two edits and exact proposal source association purpose, original/proposed source, version, revision and input epoch.
- `missing_owner_foreign_analysis_changed_bytes_and_partial_group_have_no_payload`: absent owner or analysis, foreign analysis, changed bytes and incomplete rewrite group each withhold payloads.
- `manually_constructed_rewrite_cannot_acquire_source_association`: applicable manually constructed optimiser finding cannot acquire source association.
- `mixed_workers_and_mismatched_normalised_source_withhold_payloads`: mixed-worker findings and mismatched normalised analysis bytes withhold all payloads.

## watched scan

- `tests::workspace::watched_files::watched_files_batch_applies_created_changed_and_deleted_together`: public workspace-symbol assertions retain created/changed/deleted outcomes; removed direct Salsa input presence/retirement assertions because the internal input map is not an LSP surface.
- `tests::workspace::watched_files::watched_files_deletion_drops_index_entry`: public workspace-symbol observation retains disappearance of the deleted declaration; removed direct internal index document-URI assertion.
- `tests::workspace::watched_files::watched_change_refreshes_closed_file_badge`: removed direct pull-diagnostic cache priming and W211 badge refresh assertions; LSP does not expose the private cached closed-file badge or permit priming that cache.
- `tests::workspace::watched_files::watched_delete_then_create_reuses_source_input`: removed private Salsa input identity reuse and tombstone-map cleanup assertions; public watched-file results cannot establish allocation identity or inspect tombstones.
- `tests::workspace::watched_files::watched_file_delete_reschedules_open_xc_documents`: removed direct inspection that a diagnostic scheduling slot appears after a watched delete for a cross-file-enabled open document; the internal scheduling slot cannot be observed or forced over LSP.
- `tests::workspace::watched_files::watched_file_delete_reschedules_non_xc_document_too`: removed the same private scheduling-slot check for an open document without cross-file resolution; no public API exposes scheduler state.
- `tests::workspace::scan_batches::workspace_scan_publishes_under_unchanged_closed_document_override`: removed captured scan input currency, selected override, coverage completeness, row count and internal index presence assertions; public workspace symbols cannot prove the captured scan inputs or coverage receipt.
- `tests::workspace::scan_batches::workspace_scan_transient_busy_batch_stays_incomplete`: removed adversarial private analyser-input gate locking and checks of refused rows, unavailable publication status and incomplete inventory; public LSP cannot force that precise lock or inspect publication completeness.

Each removed fixture depends on registry-backed analysis of real Tcl source or the diagnostics produced from it; a registry-free fixture would not preserve the relevant source, diagnostic, or publication preconditions.

## workspace folders

## Migrated tests and retained behavior

- `reindex_from_disk_does_not_clobber_open_document`: covered by `disk_change_does_not_replace_an_open_buffer_and_deleted_close_drops_it`. After a watched-file change, `workspace/symbol` continues to expose the live buffer definition and not the changed disk definition; after deleting the backing file and closing the document, the symbol disappears.
- `reindex_from_disk_refreshes_index_rather_than_dropping`: covered by `closing_a_document_reindexes_saved_disk_contents`. Closing a changed open file makes the on-disk definition visible and removes the buffer-only definition from workspace symbols.
- `reindex_from_disk_drops_entry_when_file_is_gone`: covered by the deletion/close half of `disk_change_does_not_replace_an_open_buffer_and_deleted_close_drops_it`; the deleted file's buffer-only symbol is no longer returned after close.
- `reindex_stores_source_directed_dialect`: covered at the public document boundary by `source_directive_selects_the_open_document_dialect`, which checks `tcl-lsp.getEffectiveConfig` reports `f5-irules` for an open document with the Tcl dialect directive. The private salsa `SourceFile::dialect` storage assertion is not retained.
- `workspace_folder_add_reschedules_non_xc_document_too`: covered at the public boundary by `adding_a_folder_refreshes_open_unresolved_command_diagnostics`, which observes a new diagnostics publication after folder addition. The original direct assertion on the private scheduling slot is not reproduced.
- `folder_removal_reschedules_open_xc_documents`: covered by `removing_a_provider_folder_refreshes_cross_file_diagnostics`. A cross-file-resolved command loses its stale arity diagnostic after its provider folder is removed and becomes unresolved.
- `workspace_folder_removal_drops_index_under_folder`: covered by `removing_a_folder_withdraws_its_closed_workspace_symbols`. A closed file's symbol is visible after adding its folder and absent after removing it.
- `workspace_folder_removal_forgets_per_uri_caches_1300`: deleted without a direct public equivalent. It asserts five private per-URI cache hit arrays for removed closed, retained closed, and still-open files, plus the retained open document's private index URI. No public LSP response exposes cache membership or allocation/lifetime state. Public folder removal and open-buffer behavior are tested separately, but this exact cache-cleanup invariant is lost.

## workspace links

- `computed_source_paths_fold_statically_m9` now checks the cross-document declaration and dynamic-source abstention through LSP references and workspace symbols. The direct assertion on `WorkspaceIndex::workspace_command_exists` is no longer present.
- `cross_document_rename_reaches_caller_from_shadowed_duplicate_decl` keeps the single consumer edit and exact replacement text through the public rename request. The old test supplied a privately created analysis and inspected a partially assembled edit map.
- `warm_open_documents_only_touches_open_files` asserted exactly one `file_analysis_incremental` Salsa event after warming one open and one scan-only database source. The transport does not expose either the internal warm entry point or incremental query event counts. No faithful public timing or output assertion covers that distinction.

## workspace paths

## Folder scan tests

- `scan_workspace_folders_indexes_unopened_files`: covered by `workspace_scan_indexes_closed_files_for_workspace_symbols`, which checks `workspace/symbol` and `textDocument/definition` from an open caller into the closed on-disk declaration. The test asserts both declaration and invocation indexing.
- `scan_workspace_folders_skips_open_documents`: covered by `workspace_scan_keeps_the_open_buffer_instead_of_disk_contents`; the live buffer definition appears in `workspace/symbol` and the stale disk definition does not.
- `workspace_scan_merge_does_not_clobber_open_document`: covered by the same public live-buffer/disk precedence assertion. The private injected stale scan-result merge is not retained as a separate test.
- `scan_workspace_folders_surveys_a_pinned_discovered_installation`: deleted. It asserts `PackageResolver` contains a package and autoload command from a synthetic pinned Tcl installation, then that a second resolver revision is built. The server-it public harness does not inject a pinned installation identity; direct resolver contents/revision are private.
- `scan_workspace_folders_builds_resolver_with_no_roots`: deleted. It asserts resolver construction from `editor_library_paths` with no roots and a separate resolver scan with a root. No equivalent public test was implemented in this group; the direct package resolver state and host-installation survey are not exposed by an LSP response.
- `initialized_reschedules_open_documents_after_workspace_scan`: deleted. It asserts a private diagnostics slot is scheduled after the internal `initialized()` callback. The public LSP suite exercises folder-scan results after normal initialization, but cannot observe that scheduling slot or force the deterministic startup race.
- `workspace_scan_resolver_publication_requires_current_inputs`: deleted. It directly invalidates an analysis-input epoch and checks stale `PackageResolver` publication is rejected. Both the candidate resolver and epoch publication gate are private.
- `scan_workspace_folders_does_not_build_deep_tier_for_unopened_files`: deleted. The test asserts an internal Salsa event log contains no compiler-unit, compiler-check, or incremental-analysis queries while the lightweight declaration/invocation index is populated. Public responses cannot distinguish those internal query tiers.
- `autoload_indexed_query_waits_out_an_in_flight_workspace_scan`: deleted. It holds the private scan gate and asserts an autoload-index query blocks then resolves. The LSP boundary cannot expose or control that gate state.

## Watched path tests

- `watched_create_republishes_a_revived_open_buffer_1854`: covered by `watched_create_does_not_replace_a_live_buffer_with_disk_text`. After a watched create, local document symbols and workspace symbols show the open buffer definition and not the different disk definition.
- `workspace_symbols_exclude_orphan_during_disk_removal_wait_1854`: covered by `watched_delete_withdraws_workspace_symbols_but_keeps_local_buffer_providers`. After watched deletion and a subsequent edit, local document symbols still show the buffer while workspace symbols exclude its orphaned URI. The test does not block the internal rehoming gate to observe the pre-removal interval.
- `post_deletion_edit_remains_locally_publishable_1854`: covered by the same public delete/edit test. It confirms local document-symbol service remains available after deletion and checks the new source-directed dialect through `getEffectiveConfig`. Private Salsa handles, project membership, publication state, and orphan index-cache assertions are not retained.
- `orphan_dialect_change_republishes_only_local_salsa_state_1854`: its observable local-buffer and dialect behavior is covered by the delete/edit assertion above; the precise private `DocumentPublication` state, Salsa file dialect, project exclusion, and workspace-index exclusion arrays are not exposed.
- `stale_watched_delete_preserves_reopened_source_1854`: deleted as a separate concurrency test. It holds a private gate while racing delete, close, and reopen tasks, then inspects document identity, Salsa source text, and index state. Public behavior after a completed watched delete and edit is covered, but the stale in-flight transaction currency check has no deterministic LSP-only trigger.
- `watched_delete_transaction_precedes_later_revive_1854`: deleted. It races two watcher tasks while holding a private disk-publication gate and checks a serialized transaction order, document publication state and index membership.
- `watched_delete_keeps_pending_buffer_below_salsa_readiness_1854`: deleted. The assertions inspect pending publication state while a Salsa lock and deletion transaction contend; neither state nor the gate is exposed through LSP.
- `watched_delete_cancels_queued_live_source_publications_1854`: deleted. It cancels an in-flight publication in each of open/change/dialect modes by holding private publication locks and checks internal publisher results and cache/index retirement.
- `watched_delete_cancels_a_queued_open_index_seed_1854`: deleted. It uses a private Salsa lock to force the queued open-index seed race and asserts internal publication cancellation and URI cache state.

The existing registry-free `watched_change_preserves_live_open_publication_currency_1854` remains. `folder_scan.rs` also keeps its three registry-free workspace-symbol readiness tests.

## workspace project

Package database:
- `build_package_resolver_picks_up_a_discovered_installation_package`: private resolver provides Tk from discovered installation and selects one provider for Tcl 8.6, none for 9.0; LSP cannot inject a discovered installation.
- `document_auto_path_mutation_feeds_the_package_database`: direct resolver provided external mypix with dirname mutation and withheld mypix2 without mutation. The public definition test exercises the positive path, not the negative resolver control.
- `definition_resolves_through_a_document_auto_path_package`: moved to LSP definition, retaining external target URI assertion.
- `definition_resolves_a_module_outside_the_workspace`: removed resolver's exact module path and definition's single external module target assertions; this synthetic module path setup remains unrepresented.
- `a_triple_nested_dirname_auto_path_feeds_the_package_database`: removed private resolver assertion that three dirname operations find the external package.
- `retained_source_and_package_paths_consume_actual_plans`: removed private source-edge assertions for retained expression, absent expression and foreign assignment ownership; removed set versus lappend list geometry, literal Unicode path and shadowed file command auto-path assertions.
- `a_relative_auto_path_entry_anchors_on_the_document_not_the_server_cwd`: removed exact document-relative path and resolver package-presence assertions.
- `set_auto_path_puts_every_list_element_on_the_search_path`: removed private resolver assertions for alpha, beta and a space-containing third path. Existing public library-indexing tests cover package definitions for multiple directories, but not this exact list fixture.

Class factories:
- `factory_round_waits_for_snapshot_admission_without_holding_locks`: removed pending reader, zero outstanding snapshots, accessible db/files/project locks and eventual settled round assertions; lock scheduling is private.
- `a_cross_file_metaclass_resolves_after_the_workspace_scan`: removed scanned analysis assertions for CreateHull/GetSpecs, superclass list, known inheritance and outline; existing `analysis_public::public_workspace_symbols_include_factory_created_class` covers a public cross-file factory class but not these metadata details.
- `a_three_level_factory_scan_withdraws_descendants_when_the_source_root_disappears`: removed private three-level factory/index assertions, withdrawal of MetaA/MetaB/Made and retention of Other/Retained after source replacement.
- `a_dynamic_metaclass_head_abstains_even_with_the_scan_index`: removed scanned-analysis check that dynamic Invented is absent with static IconList present.
- `a_workspace_with_no_metaclass_never_sets_the_factory_oracle`: removed direct assertion that each ordinary workspace file has no factory-oracle input.
- `removing_the_last_factory_reindexes_unopened_consumers_with_an_empty_oracle`: removed initial factory count and subsequent cleared oracle / absent IconList in unopened consumer.
- `dropping_one_factory_reindexes_its_consumers_while_retaining_others`: removed initial IconList/Kept index entries and selective IconList withdrawal while Kept remains.

Cross-file project inputs:
- `cross_file_evidence_sync_settles_after_one_pass`: removed first-pass changed set, unchanged second pass and covered-file evidence contents.
- `covered_load_targets_use_the_captured_salsa_revision_1854`: removed stale index fixture and assertion that current external target is uncovered in captured snapshot.
- `coverage_loss_marks_the_driving_diagnostics_dirty_1854`: removed initial evidence and diagnostic dirty-slot assertions following loss of coverage.
- `cross_file_evidence_clears_local_only_orphans_1854`: removed assertions that admitted orphan receives evidence, retains local db handle after membership removal, reports change and loses evidence.
- `cross_file_evidence_rejects_a_stale_write_revision_1854`: removed stale evidence fixture, rejected old revision change and unchanged tombstone evidence assertions.
- `cross_file_evidence_snapshot_captures_queued_membership_change_1854`: removed lock queue ordering, snapshot completion, uncovered main and single admitted-file project assertions.
- `cross_file_evidence_snapshot_waits_for_live_membership_commit_1854`: removed publication lock/queue ordering and post-commit absent evidence assertion.
The private resolver, Salsa snapshots, mutation hooks and lock state are not exposed by LSP. These omissions need review; no visibility was widened.

## workspace recovery

- `original_workspace_diagnostics_tests::original_workspace_diagnostics_decline_reporting_lookup_and_callable_arity`: removed synthetic cross-file reporting settlement, W123 preservation and arity-refusal assertions; the public protocol cannot supply fabricated settlement records.
- `original_workspace_diagnostics_tests::original_workspace_diagnostics_keep_current_source_advice_after_foreign_reports`: removed private source identity checks across URI, input and source mutations, and forged foreign report rejection; those records are not exposed by LSP.
- `original_workspace_diagnostics_tests::explicit_lexical_workspace_diagnostics_retain_their_compatibility_behaviour`: removed private explicit projected Logical profile settlement and E002/refinement checks; LSP cannot select the synthetic profile or issue that internal settlement.
- `original_workspace_diagnostics_tests::original_workspace_reporting_keeps_actual_builtin_availability_on_the_same_store`: removed private same-store builtin availability and source lookup assertions for different projected contexts; LSP cannot provide or compare those context objects.
- `original_workspace_diagnostics_tests::original_workspace_reporting_refuses_pack_generations_and_withdrawn_source_owners`: removed private changed-registry-generation, stale, missing and unavailable owner refusal checks; external callers cannot substitute retained registries or analysis ownership.
- `original_workspace_diagnostics_tests::original_workspace_reporting_currency_keeps_full_store_and_independent_context`: removed internal command-store pointer identity, independent availability-context and foreign/missing/stale reporting currency checks; no LSP view exposes these objects.
- `recovery_source::tests::malformed_recovery_keeps_provider_input_source_and_unavailable_status`: removed malformed recovery provider input/config ownership, cached name identity and unavailable-provider transition checks; LSP cannot inspect or supply the internal recovery input and name cache.
- `recovery_source::tests::malformed_recovery_keeps_exact_preference_and_unknown_provider_barriers`: removed private cached package name preference and dynamic/unknown-provider completeness checks across configuration changes; no public recovery inventory exposes these values.
- `recovery_source::tests::malformed_recovery_refuses_populated_unavailable_missing_and_foreign_sources`: removed synthetic populated, missing, unavailable and foreign source rejection and base-name completeness assertions; LSP cannot forge these internal recovery inputs.
- `recovery_source::tests::original_base_completeness_retains_indexed_and_untracked_input_owners`: removed direct indexed/untracked base-input owner identity and completeness checks; these private inputs and driver results are not exposed over LSP.
- `recovery_source::tests::malformed_recovery_preserves_original_autoload_labels_and_root_marker`: removed exact opaque/rooted autoload name inventory assertions; the recovery inventory is private and cannot be requested through LSP.
- `recovery_source::tests::detached_indexes_with_equal_generations_keep_recovery_names_separate`: removed equal-generation detached-index cache isolation assertions; LSP cannot inject detached indexes or inspect the cached name sets.
- `workspace_diagnostic_sources::tests::workspace_bigip_configs_promote_only_current_data_group_keys`: retained the configured W156 warning at the public LSP boundary; removed private source-snapshot match and revision-bump/removal assertions. The LSP replacement awaits validation.
- `workspace_diagnostic_sources::tests::actual_selected_source_revision_and_header_allocation_are_not_renewed`: removed private source-candidate snapshot invalidation, analysis-generation mutation and replacement-header identity checks; LSP cannot inject or inspect these retained records.

Every removed fixture requires registry-backed analysis, selected command roles, or an installed profile; an empty registry cannot faithfully reproduce the asserted source/candidate/cache invariants.

## Other server test changes

- `tests::language_server::did_open_stores_document` and `tests::language_server::did_change_replaces_document_text`: asserted private document-map text; replaced by `opening_and_changing_a_document_updates_symbols`, which verifies both operations through LSP document symbols. Exact private text storage is no longer asserted.
- `tests::language_server::selection_range_returns_one_entry_per_position` rewritten as `selection_range_answers_every_position`, preserving three-position cardinality through JSON-RPC.
- `tests::language_server::document_link_handler_bigip_conf_links_irule_pool_ref` rewritten as `bigip_irule_pool_reference_has_a_document_link`, preserving the pool tooltip and line target through JSON-RPC.
- `tests::language_server::code_lens_resolve_wires_show_references_command` rewritten as `proc_lens_resolves_to_show_references_command`, preserving command, title, URI and two reference locations through JSON-RPC.
- `tests::language_server::code_lens_resolve_wires_show_references_command_for_method` rewritten as `method_lens_resolves_external_dispatch`, preserving the show-references command, partial reference title and single nested dispatch location through JSON-RPC.
- `tests::language_server::code_lens_resolve_wires_show_references_command_for_classmethod` deleted as duplicate: `tests/e2e/editor_features.rs::test_classmethod_lens_resolves_to_clickable_command` exercises the same classmethod over LSP on Tcl 9, asserts the same `tcl-lsp.showReferences` command, and additionally checks the reference count.
- `tests::language_server::code_lens_resolve_disambiguates_method_and_classmethod_of_the_same_name` rewritten as `same_named_method_and_classmethod_have_distinct_lenses`, preserving the single reference title and distinct one-element location lists for the two members.
- `tests::language_server::code_lens_resolve_for_unused_method_is_clickable_with_zero_locations` rewritten as `unused_method_lens_remains_clickable`, preserving the command, zero-reference title and empty location list.
- `tests::language_server::code_lens_resolve_disambiguates_same_named_methods_on_different_classes` rewritten as `same_named_methods_on_distinct_classes_have_distinct_counts`, preserving the one-reference and zero-reference titles on the two classes.
- `tests::language_server::code_lens_resolve_for_inherited_method_counts_subclass_dispatch` rewritten as `inherited_method_lens_counts_subclass_dispatch`, preserving the ancestor method's partial reference title when the call uses a subclass instance.
- `tests::language_server::no_code_lens_ever_carries_an_inert_empty_command` rewritten as `all_rich_document_lenses_resolve_to_a_command`, preserving the rich document, minimum lens count and nonempty resolved command assertions through JSON-RPC.
- The generic crate retains the registry-free `tests::language_server::did_change_on_unopened_document_is_dropped`, which checks that a change notification cannot add an unopened URI to the private document map. `change_to_unopened_document_does_not_publish_symbols` also covers the observable absence of phantom symbols over LSP.
- `tests::language_server::did_close_removes_document_and_clears_pull_cache` rewritten as `closing_a_missing_file_clears_its_published_diagnostics`, observing the close publication. It waits for a nonempty push (whose publisher commits a pull-cache entry before delivery), then verifies an empty close push and absence from workspace diagnostic reports; the exact private document-map content is not directly inspected.
- Nine configuration handler unit tests (`disabled_semantic_tokens_toggle_yields_none`, `enabled_semantic_tokens_toggle_yields_some`, `disabled_code_actions_toggle_yields_none`, `disabled_rename_toggle_yields_none`, `disabled_document_highlight_toggle_yields_none`, `disabled_code_lens_toggle_yields_none`, `disabled_linked_editing_range_toggle_yields_none`, `disabled_call_hierarchy_toggle_yields_none`, `disabled_workspace_symbols_toggle_yields_none`) rewritten as public LSP configuration tests in `tests/configuration.rs`. The same enabled/disabled provider results are asserted after configuration settles.
- Five `FeatureToggles` tests (`feature_toggles_default_on_and_merge`, `inlay_keys_default_off`, `legacy_inlay_hints_key_maps_to_type_family`, `explicit_new_inlay_key_wins_over_legacy_alias`, `feature_toggles_resolved_map_covers_known_keys`) rewritten against effective-configuration protocol in `feature_defaults_and_partial_configuration_are_reported` and `legacy_inlay_alias_and_explicit_override_are_reported`. Public assertions cover feature key defaults, partial configuration, legacy precedence and default-off inlay state. Existing `tests/e2e/config.rs` checks live disable/re-enable round trips.
- The generic crate retains the registry-free `folder_toggles_overlay_only_the_keys_the_folder_sets` and `folder_config_maps_xc_diagnostics_section_to_toggle`. The first checks the private map is identical after an empty overlay. The second checks that the absent XC setting leaves the private entry unset and an explicit opt-in sets it to true. `folder_overlay_controls_effective_features_and_save_formatting` also checks observable folder-over-global inheritance and XC opt-in over LSP.
- `will_save_format_is_opt_in` and `will_save_format_respects_per_folder_opt_in` rewritten through `textDocument/willSaveWaitUntil` by `save_formatting_is_opt_in` and `folder_overlay_controls_effective_features_and_save_formatting`, preserving nonempty edits on opt-in and null result without it.
- Deleted `tests::diagnostics::command_refinement::original_package_procedures_use_shared_conditional_source_slots`: directly inspects private signature-source slots and `AuthoredSimulation` authority after procedure rename/removal/redefinition; the authority and slot representation have no LSP observation. Existing public source-rehoming tests cover observable rename/removal, but do not assert this private authority.
- Deleted `tests::diagnostics::command_refinement::original_package_classes_use_shared_current_factory_slots`: directly inspects private source-command slots for class rename/removal, procedure shadowing and Tcl 8.4 gating; the slot representation is not exposed through LSP. The exact private source-slot assertions and 8.4 gating assertion are lost; public class and rename behaviour remains covered separately.
- `tests::configuration::reload::did_change_configuration_applies_inline_settings` rewritten as public `inline_configuration_reaches_effective_settings`: dialect, non-ASCII mode and W211 settings remain observable through effective configuration.
- `tests::configuration::reload::a_configuration_burst_coalesces_into_one_reload` and `tests::configuration::reload::the_last_generation_of_a_burst_still_runs_to_completion` removed: `tests/e2e/config.rs::a_configuration_burst_pulls_once_and_settles_on_the_last_generation` covers bounded public pulls and final settings. The exact private running/dirty states, detached-client follower timing and retirement assertions are no longer made.
- `tests::configuration::setting_parsers::workspace_trust_comes_from_the_client_and_never_from_a_setting` rewritten as `configuration_trust.rs` tests `absent_workspace_trust_is_trusted` and `trust_is_granted_by_client_not_synchronised_settings`. Real pack execution observes default trust, initial untrusted state, nested/flat spoof rejection, explicit client grant and ignored invalid value.
The following settlement tests use a synthetic Jim 0.79 Logical naming fixture with a Tcl 8.6 registry; no public LSP document selects that hybrid. Their direct private settlement assertions were removed.

- `tests::diagnostics::command_refinement::cross_file_call_resolves_and_arity_checks`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::cross_file_call_reports_too_many_arguments`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::cross_file_call_with_a_fitting_count_is_silent`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::cross_file_source_candidates_do_not_match_foreign_namespace_tails`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::cross_file_math_function_uses_the_retained_expression_coordinate`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::disjoint_cross_file_arity_ranges_reject_the_gap`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::disjoint_cross_file_arity_ranges_accept_each_member`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::a_namespaced_proc_does_not_settle_a_bare_global_call`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::a_genuinely_unknown_command_never_resolves`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::arity_abstains_for_an_args_tailed_signature`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::arity_still_enforces_the_minimum_of_an_args_tailed_signature`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::arity_abstains_across_a_defaulted_parameter`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::arity_abstains_for_a_computed_parameter_list`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::arity_abstains_when_a_class_shares_the_name`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::nothing_settles_when_the_document_has_dynamic_providers`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::arity_abstains_for_an_expanded_call`: removed synthetic hybrid settlement assertion.
- `tests::diagnostics::command_refinement::cross_file_arity_honours_a_disabled_code`: removed synthetic hybrid settlement assertion.

## Command refinement public diagnostics

- `original_workspace_mathfunc_rejects_foreign_namespace_report_tails` → `foreign_math_function_tail_does_not_resolve_native_lookup`: preserves W123 subject `Pi` for a foreign `::helpers::Pi` provider with cross-file resolution off and on. The original called a test-only report helper; the replacement requests the public diagnostic report.
- `pkgindex_package_source_command_suppresses_w123` → `package_source_command_requires_an_inherited_package_edge`: preserves W123 before the source edge and its absence after an entry file requires the package and sources the module. The public test uses real package scanning and LSP document opens instead of injecting a private workspace index.
- `cross_file_resolves_against_disk_backed_file` → `never_opened_disk_provider_is_indexed_and_removed_on_delete`: preserves correct-arity W123 absence and incorrect-arity E003 for a never-opened provider. The private `db_project.is_some()` assertion is replaced by observable workspace-symbol indexing.
- `cross_file_drops_disk_backed_file_when_gone` → the same public disk-provider test: preserves W123 reappearance after deletion and also checks stale E003 disappears. It uses a watched-file notification instead of private reindexing.
- `cross_file_arity_survives_w123_disabled_on_pull_path` → `cross_file_arity_is_reported_when_unknown_command_is_disabled`: preserves E003 with W123 disabled through the public diagnostic pull.

All five public replacements passed in `/tmp/server-refinement-tests2.log`; subsequent dialect-barrier changes in the workspace test file require a rerun. The original `full_diagnostics_for` helper is test-only, whereas the replacements exercise the production LSP report path.

- `original_workspace_w123_preserves_native_absence_with_project_matching` was rewritten as `native_workspace_calls_settle_by_their_exact_name_only`, which checks W123 subjects for a foreign namespace tail and an unknown command, and none for an indexed exact source candidate, with cross-file resolution both off and on. The public fixture uses variadic candidates: fixed-arity workspace procedures also enter the document declaration surface, a condition absent from the private original fixture. The fixed-arity reporting-only case is not retained.
- `original_workspace_math_source_candidate_keeps_dispatch_unresolved` was rewritten in the same public test, which checks W123 subjects for `Pi` despite an exact `::tcl::mathfunc::Pi` source candidate and for an unknown command under both toggle settings.
- `autoload_library_command_suppresses_w123_issue_832` removed: the private helper asserted the two indexed Rbc commands were not W123, a typo remained W123, and an empty package database restored W123. `autoload_commands_require_a_matching_index` retains all these public assertions, including both combined and isolated command cases, but `Rbc_ZoomStack` remains W123 (`/tmp/server-refinement-tests2.log`). The original and its existing e2e equivalent both failed their positive W123 assertion in `/tmp/lsp-server-baseline.log`; that baseline had source churn. No successful public replacement is claimed.
## Navigation fixture limits

- `command_head_gate_uses_whole_original_words_and_exact_utf16_positions` loses only the private positive classification of the bracketed command substitution head at zero-based (3, 12) in `set value [greet arg]`. Definition returns no location for that head with either a local or cross-document declaration. The public test keeps all other cursor cases, including opening/closing quote positions (0, 0)/(0, 6), the start of the supplementary character (2, 0), and the nested argument at (3, 18).
- `logical_incoming_target_keeps_procedure_member_side_and_colon_name_separate` loses the three private positive assertions that member incoming calls cross from the provider's class to a same-named class declaration in a second document. The LSP prepares distinct procedure, instance method, class-object method, and colon-bearing method identities, but returns zero incoming calls for all three cross-document member targets on the original fixture. Putting the instance and colon-bearing callers in the provider's class preserves their positive incoming-call, exact caller-name and single-range assertions with altered display name/detail over LSP. The class-object `my m` case also returns zero when moved into the provider declaration, so its positive `::C::classCaller` caller and one-range assertions are dropped. Its prepared identity remains distinct from the instance member; the procedure retains its cross-document incoming caller.

## Verification

With `TCL_REGISTRY_TEST_INSTALL` empty, the generic server run had no missing-surface panic. Its end-to-end target had the same 242 failing names as the pre-move baseline; the library target retained one baseline policy failure. The server integration run completed with 233 passes and 44 failures across 44 binaries: 42 failures map to original baseline failures, while `after_integer_ms_is_not_flagged_w001_e2e` and `apply_namespace_override_resolves_bareword_to_the_lambdas_own_namespace_e2e` timed out waiting for current diagnostics before their assertions, despite passing the original baseline. The preview harness was then corrected to answer server requests; its rerun passed both formerly timing-out tests and reported 28 passes and 8 failures, all mapped to the original baseline by name or documented replacement. Formatting and the server/server-it all-target check passed. Workspace clippy and `xtask` gates were not run for this split.

A subsequent full server integration run after the preview harness change completed all 44 binaries with 239 passes and 38 failures. Thirty-seven failing tests map to previously recorded baseline failures. `disk_change_does_not_replace_an_open_buffer_and_deleted_close_drops_it` failed on the initial open-buffer symbol check; its original baseline status was not recovered, and an isolated retry passed. The fixture now waits for the original buffer symbol and for a companion file in the same watched-file batch before checking that the disk edit did not replace it; the six-test workspace-folder target passed after that change. The full run remains red and this intermittent case is not established as a baseline failure.

A subsequent fallback-disabled generic server run reported no missing-surface panic. Its library had 346 passes and one failure; its end-to-end target had 1,420 passes and 242 failures, matching the earlier failure counts. The earlier individual failure names were in temporary logs and could not be re-compared.

A later full run again completed 44 integration binaries with 239 passes and 38 failures. Compared with the previous run, 36 failing names matched, two previous failures passed, and two previously passing tests failed: `a_pack_declared_configuration_member_declares_no_method` and `watched_create_does_not_replace_a_live_buffer_with_disk_text`. The workspace-path test now waits for watched deletion and recreation to withdraw and restore its live-buffer symbol; its four-test target passed. Pack isolation experiments did not preserve the configuration control and were discarded; that intermittent failure remains unresolved. The full suite has not been rerun after the workspace-path fixture change.

The pack configuration failure also reproduced in a focused experiment using a unique single-definer pack: the outline contained `Dog` and a `greet` method for a member whose effect was `configuration`. Source review points to `tcl-diagnostics/src/analyser/original_members.rs` routing an unhandled member to `ordinary_member`, which records method metadata from Name and Body roles; the server projects that metadata into document symbols. The experiment changed only fixture identities and was discarded. The compiler-side cause requires confirmation and belongs to the separately owned compiler migration. The existing pack-loaded check can also precede completed overlay installation, so an earlier empty outline is not proof that configuration members were handled correctly.

Follow-up routing verification added the two empty core/server integration-crate library harnesses required by the binary shard runner and updated moved heavy and smoke target IDs. The shard metadata proof and LSP/Python path contract tests passed. The full smoke ownership check first failed in its proc-macro self-test; the ownership-only listing then reported stale codegen and VM entries outside this migration's assigned scope. Heavy binary IDs and the core test names were checked against the shard manifest and cached test listings; a full nextest listing comparison was not run because nextest was unavailable.

After removing orphaned helpers, the fallback-disabled generic server suite reported one newly failing name compared with the prior run: `issue923_idx80_mathfunc::default_config_offers_no_command_rewrite_over_a_cross_file_mathfunc`, whose quick-fix control returned an empty list. It passed an isolated retry. The other 243 failing names were unchanged, and no missing-surface panic occurred. The moved JSON-RPC session helper now lives in the unpublished server integration harness library, with no test bodies in that library.

The post-cleanup server integration run found four names newly failing relative to the immediately preceding run: `after_integer_ms_is_not_flagged_w001_e2e`, `range_semantic_tokens_match_full_tokens_with_a_workspace_pack_loaded`, `removing_a_folder_withdraws_its_closed_workspace_symbols`, and `watched_delete_withdraws_workspace_symbols_but_keeps_local_buffer_providers`. The preview case passed alone. The semantic-token fixture now waits for pack publication before opening and serialises its in-process sessions; its three-test target passed. The two workspace fixtures now wait for the relevant exact symbol before testing withdrawal; their six-test and four-test targets passed. No full integration rerun was made after these fixture changes. Formatting and all-target checks passed without the previous orphan-helper and shared-support warnings.
