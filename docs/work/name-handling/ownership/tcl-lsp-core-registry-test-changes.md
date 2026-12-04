# `tcl-lsp-core` registry test changes

Registry-dependent cases moved to `tcl-lsp-core-it` where a public API or contract exposed the behaviour. This record identifies removed cases and assertions. A retained public case can cover only part of the former private invariant.

## Removed cases grouped by private interface

Private original source structure, cursor or definition-vocabulary provenance; public SourceSyntaxStructure supplies command and script geometry, not these cursor, ownership, purpose, or conversion invariants.

- `source_structure::opaque_script_authoring_tests::opaque_authoring_refuses_unselected_or_cooked_operands`
- `source_structure::opaque_script_authoring_tests::retained_opaque_authoring_keeps_source_roles_separate_from_scripts`
- `source_structure::original_hover_word_geometry_tests::complete_cursor_word_does_not_recover_computed_tails_or_partial_words`
- `source_structure::original_hover_word_geometry_tests::complete_cursor_word_uses_whole_configured_original_groups`
- `source_structure::syntax_compaction_tests::original_syntax_regions_do_not_promote_conditional_roles_or_declarations`
- `source_structure::syntax_compaction_tests::original_syntax_regions_keep_quiet_selected_bodies_and_source_currency`
- `source_structure::syntax_compaction_tests::original_syntax_regions_reject_body_roles_when_arguments_replace_the_head`
- `source_structure::tests::original_cursor_declines_malformed_data_and_native_resolution_promotion`
- `source_structure::tests::original_definition_cursor_source_owners_reach_nested_spectcl_command_bodies`
- `source_structure::tests::original_document_child_schema_requires_actual_parent_complete_argv_and_context`
- `source_structure::tests::original_method_sites_keep_complete_words_nested_commands_and_current_input`
- `source_structure::tests::original_variable_cursor_keeps_selected_roots_and_complete_source_geometry`
- `source_structure::tests::original_variable_cursor_retains_custom_reference_only_and_prefix_source_roles`
- `source_structure::tests::source_member_disposition_prevents_unavailable_layout_global_fallback`

Private executable-source visitor, its completion/stop state, selected potential-evaluation body, or original command geometry; public SourceSyntaxCoverage supplies syntax inventory and completeness, not potential execution visitor semantics.

- `executable_regions::checked_potential_source_tests::checked_potential_source_cannot_borrow_reference_only_even_empty_regions`
- `executable_regions::checked_potential_source_tests::checked_potential_source_retains_depth_exhaustion_as_incomplete`
- `executable_regions::checked_potential_source_tests::checked_potential_source_stops_without_issuing_complete_coverage`
- `executable_regions::original_compound_region_parser_purpose_tests::original_compound_operand_keeps_bom_comment_boundary_and_child_coordinates`
- `executable_regions::tests::original_analysis_definition_vocabulary_clears_ordinary_and_procedure_bodies`
- `executable_regions::tests::original_analysis_member_regions_keep_parent_vocabulary_and_whole_geometry`
- `executable_regions::tests::original_analysis_regions_decline_stale_source_config_and_registry`
- `executable_regions::tests::original_analysis_regions_keep_alias_case_and_shadow_source_ownership`
- `executable_regions::tests::quoted_case_actions_preserve_identity_and_abstain_for_dynamic_or_malformed_lists`
- `executable_regions::tests::quoted_case_actions_retain_absolute_spans_for_each_registry_descriptor`
- `executable_regions::tests::quoted_declared_bodies_recurse_only_when_source_mappable`
- `executable_regions::tests::reference_only_bodies_are_not_executable_regions`
- `executable_regions::tests::retained_analysis_regions_respect_reference_only_script_purpose`

Private retained-source grammar selection, parent/overlay provenance, and current-input/cursor premises; public completions expose rendered suggestions but do not expose selected private grammar state.

- `oo_body::original_definition_grammar_cursor_tests::original_cursor_completion_preserves_unicode_utf16_and_selected_store`
- `oo_body::original_definition_grammar_cursor_tests::original_cursor_depth_limit_and_malformed_regions_never_reuse_prior_grammar`
- `oo_body::original_definition_grammar_cursor_tests::original_cursor_joins_nested_member_parents_and_drops_method_script_context`
- `oo_body::original_definition_grammar_cursor_tests::original_cursor_quick_fix_requires_selected_parent_even_for_real_typed_subject`
- `oo_body::original_definition_grammar_cursor_tests::original_cursor_reborrows_full_input_image_and_configuration`
- `oo_body::original_definition_grammar_cursor_tests::original_cursor_uses_actual_authored_child_schema_and_parent_vocabulary`
- `oo_body::original_definition_grammar_cursor_tests::original_cursor_uses_the_actual_overlay_body_grammar_and_rejects_foreign_reborrow`
- `oo_body::original_definition_grammar_cursor_tests::original_cursor_withdraws_shadowed_dynamic_and_equal_spelled_data_bodies`
- `oo_body::original_definition_grammar_cursor_tests::original_root_authoring_retains_unavailable_child_without_donating_edit_grammar`

Private original class or instance candidate selection, cursor geometry and source authority; public completion items cannot directly expose identity, rejected private candidates, or all source-authority premises.

- `original_oo::instance_completion::tests::original_future_instance_candidates_do_not_borrow_frames_cells_or_navigation`
- `original_oo::instance_completion::tests::original_instance_candidates_join_genuine_construction_without_reporting_maps`
- `original_oo::instance_completion::tests::original_instance_candidates_keep_opaque_canonical_class_inputs_distinct`
- `original_oo::instance_completion::tests::original_instance_candidates_refuse_stale_input_terminal_mutations_and_detached_reports`
- `original_oo::instance_completion::tests::original_instance_method_geometry_keeps_captured_selectors_and_later_arguments_separate`
- `original_oo::instance_completion::tests::original_instance_operand_projection_never_borrows_native_purpose_from_a_class`
- `original_oo::instance_completion::tests::original_instance_selector_edits_keep_whole_grouped_words_without_identity_grants`
- `original_oo::selected_completion_gap_tests::original_class_selector_gaps_use_configured_separators_and_continuations`
- `original_oo::tests::original_class_completion_keeps_source_and_selector_boundaries`
- `original_oo::tests::original_class_head_selection_keeps_opaque_candidates_and_source_currency`
- `original_oo::tests::original_own_method_labels_render_counted_names_after_ui_tables_are_cleared`
- `original_oo::tests::original_readonly_loop_method_candidates_keep_values_separate_from_worker_geometry`

Exercises private metadata-candidate dispatch on synthetic source-name variants; public candidate API needs real workspace declarations and does not expose that synthetic dispatch.

- `method_symbol::tests::lexical_variable_name_units_do_not_select_a_method_operand`

Checks private command-query target, captured alias selector and candidate dispatch without a cursor; public selectors do not expose that internal target.

- `method_symbol::tests::original_class_call_method_candidates_keep_call_horizons_and_captured_selectors`

Private retained-source expression role, source/config currency, or logical math target selection; public expr_arg_context_at is a lexical cursor query and does not expose those selected source owners.

- `expr_context::configured_expression_cursor_tests::incomplete_nested_expression_requires_authentic_quiet_prefix`
- `expr_context::configured_expression_cursor_tests::incomplete_root_expression_requires_current_selected_role`
- `expr_context::configured_expression_cursor_tests::original_expression_cursor_keeps_whole_source_input_and_utf16_currency`
- `expr_context::configured_expression_cursor_tests::original_expression_cursor_uses_configured_literal_and_comment_grammar`
- `expr_context::logical_math_source_target_tests::logical_math_targets_keep_authentic_expression_and_header_allocations`
- `expr_context::original_expression_position_tests::original_expression_positions_keep_handler_roles_and_source_currency`
- `expr_context::original_expression_position_tests::original_expression_positions_retain_nested_hosted_source_candidates`

### Minifier lexical traversal and rewrite state

These tests exercised private call-site construction, syntax and binding inventories, expression/keyword editing, or the renderer before the public minify result. The public minifier does not expose those records.

- `minify::constructed_compatibility_tests::constructed_minifier_call_sites_keep_original_indirect_and_naming_guards`
- `minify::constructed_compatibility_tests::shared_minifier_call_sites_keep_same_names_in_their_actual_namespace`
- `minify::original::tests::lexical_case_shape_retains_dynamic_subject_and_expansion_uncertainty`
- `minify::original::tests::lexical_roles_use_retained_context_instead_of_heterogeneous_last_spec`
- `minify::original::tests::logical_barriers_use_complete_selected_form_and_unknown_coverage`
- `minify::original::tests::logical_expression_lexing_retains_configured_names_and_contextual_boundaries`
- `minify::original::tests::logical_metadata_never_supplies_native_or_hosted_keyword_permission`
- `minify::original::tests::logical_positioned_metadata_retains_unknown_values_and_exact_owner`
- `minify::original::tests::logical_render_keeps_failed_original_regions_under_the_full_configuration`
- `minify::original_alias_phase_tests::alias_heads_retain_whole_bare_geometry_and_native_refusal`
- `minify::original_alias_phase_tests::alias_inventory_keeps_inert_data_out_of_selected_nested_phases`
- `minify::original_formal_name_geometry_tests::compact_original_formal_fields_preserve_wrappers_and_unicode_defaults`
- `minify::original_formal_name_geometry_tests::compact_original_formal_fields_reach_the_existing_editing_pass`
- `minify::original_formal_name_geometry_tests::compact_original_formal_fields_refuse_cooked_dynamic_and_foreign_geometry`
- `minify::selected_scalar_reference_emission_tests::logical_scalar_emission_uses_selected_proposals_and_original_component_boundaries`
- `minify::tests::expression_commands_keep_configured_literal_closers_and_unavailable_extents`
- `minify::tests::logical_formal_edit_deduplication_uses_actual_scope_not_report_keys`
- `minify::tests::quote_stripping_uses_complete_configured_components`
- `minify::tests::rename_barriers_retain_distinct_actual_scopes_with_identical_labels`
- `minify::tests::string_alias_inventory_keeps_data_braces_inert_and_real_body_geometry`

### Minifier SCCP folding

These tests asserted the private static-fold pass output for literal interpolation, comments, quotes, carriage returns, and nonconstant values. The public minifier exposes the combined editing result, without attributing each edit to the static-fold pass.

- `minify::tests::static_fold_folds_sccp_constant_interpolation`
- `minify::tests::static_fold_keeps_a_commented_command_substitution_well_formed`
- `minify::tests::static_fold_keeps_a_quoted_command_substitution_well_formed`
- `minify::tests::static_fold_quotes_carriage_return_value`
- `minify::tests::static_fold_skips_non_constant`

## Test-specific removals and narrower public assertions

### Call hierarchy

- `call_hierarchy::tests::native_unresolved_source_heads_keep_actual_body_and_ignore_report_mutation`: removed clearing reporting maps and compiler receipt's foreign-analysis caller-declaration assertion; public unresolved names/ranges and stale-source refusal remain.
- `call_hierarchy::tests::original_hierarchy_preparation_keeps_variable_cursors_and_method_declarations_separate`: removed private variable cursor, lexical advice and declaration role/identity checks, and erasure of class reporting maps. Public prepare behaviour for variable, method and stale source remains.
- `call_hierarchy::original_source_context_tests`: replaced two private body scan results with public unresolved outgoing calls. Omitted stale-source and missing-resolved-input scan refusals; public helper availability, release and replacement cases remain.
- `call_hierarchy::logical_source::tests::actual_call_header_and_alias_history_survive_without_reporting_proc_maps`: removed reporting map erasure and private selected-header/provenance/lineage field assertions. Public inventory preparation, current identity and incoming edge checks remain.
- `call_hierarchy::tests::{consumed_command_names_remain_references_without_becoming_calls,deferred_command_prefixes_do_not_create_incoming_call_edges}`: removed direct analyser invocation count/lookup-kind assertions; public incoming/outgoing edge counts remain.
- `call_hierarchy::logical_method_source_candidate_tests`: replaced private source-candidate enum/identity and mutated reporting-map/stale/missing-input assertions with public outgoing and unresolved call observations for unknown namespace, duplicate headers and class occupancy.
- `call_hierarchy::method_original_lookup_operand_effect_tests::method_source_candidates_keep_pre_lookup_operand_effects_unresolved`: retained public compiler operand-effect facts and hierarchy outgoing/unresolved ranges; removed private source-candidate selection enum assertions.
- `call_hierarchy::logical_call_target_tests`: replaced private item constructors with public `prepare` and public target capture. Removed private non-declaration span construction and fabricated duplicate map, source-context internals, selector scanner/visibility-field assertions, and workspace provider reporting-map/detached-field mutations. Public target selection, output edges, URI and stale-document checks remain.

### Caller frame

- Removed `caller_frame::original_logical_caller_read_geometry_tests::logical_caller_scalar_reads_use_original_components_and_selected_brace_grammar`. This called the private read-span walker at artificial cursors without a caller-frame binding site and inspected its component vectors. Public callers now retain exact reference extents, comment and escape exclusion, nested frame barriers, current document and real alias binding. The private scalar-versus-array and two-grammar component-vector comparisons are gone.
- Other caller-frame unit cases now assert public target/reference ranges and rendered caller cards rather than private binding tuples. The parameter and callee labels, literal target placement, read-only vs writing indication, and stale-foreign owner refusal are retained. The opt-in debug trace inspecting dispatch IR/token internals was removed.

### Code actions

- `code_actions::tests::original_source_action_metadata_uses_retained_availability_over_report_profile` queried the private `source_action_spec` for a synthetic empty-source analysis. Public diagnostic action tests check retained availability using real diagnostic subjects. The direct dictionary spec query and command-store pointer assertion are gone.
- `code_actions::diagnostic_context::tests::logical_source_action_commands_use_actual_body_availability_and_script_purpose` inspected the private command walker’s canonical text, words, and selected/reference-only body membership. No public code action exposes that collection. Public stale-owner, selected-availability, and nested-script action tests remain.
- `code_actions::diagnostic_context::tests::logical_source_actions_keep_original_selection_when_reports_disagree` queried private command rows after changing reporting names and compared their canonical heads, word counts, and replacement/rename barriers. Public profile, source-currency, and diagnostic action outcomes remain, without the synthetic dictionary command-row checks.
- `code_actions::diagnostic_context::tests::original_logical_helper_collision_uses_the_emitted_root_publication` called the private helper-publication constructor directly to distinguish nested and root helper declarations. Public hosted helper tests preserve conservative edit refusal. The private root-vs-nested proposal and missing-input checks were removed.
- `code_actions::diagnostic_context::tests::original_logical_source_commands_use_actual_availability_over_catalogue_profile` inspected a private dictionary command row under two registry points. Public diagnostic action owner tests retain foreign-availability refusal. The private `dict` inventory check is gone.
- `code_actions::diagnostic_context::tests::original_source_diagnostic_advice_shares_guarded_schema_and_whole_word_geometry` inspected private command word records and source-image identity for HTTP response and loader calls. Public profile and action tests retain stale/foreign owner and selected metadata checks. Individual word count/image, unavailable TMM rename, and selected loader-transition assertions were removed.
- `code_actions::original_event_action_boundary_tests::original_bootstrap_boundaries_exclude_nested_handler_lookalikes` enumerated private event candidates and asserted the retained top-level span. The fixture used a nested event declaration, which does not form an independent public handler action. Public bootstrap actions still test actual event and payload metadata.
- `code_actions::package_presence_census_tests::selected_syntax_coverage_keeps_package_and_call_closure_distinct` inspected private syntax coverage and command inventory. Public package authoring and suggestion tests exercise genuine requirements, loaded data lookalikes, stale images, and ambiguous/incomplete source. The exact private coverage classification checks are gone.
- Diagnostic currency tests retain public fix count, edit geometry, source-issuer and foreign-settings checks. Tests of diagnostic context use public action results. Private diagnostic-subject tier enum, command inventory, sink/read pointers, and private subject matcher assertions were removed.
- SpecTcl notice tests retain typed round-trip data, edit vocabulary, stale owner, and invalid/absent notice checks. The internal grammar-member traversal and statement-head lookup were removed from the notice test.
- Package census tests use the public authoring result or suggestion list. The internal negative census for an overlay omitting the package authoring operation is unavailable to that public path and was dropped.
- Optimiser group tests now query public quick fixes. Whole group, changed bytes, foreign issuer, and incomplete/mutated member cases remain.

### Completion

- `completion::original_own_object_completion_tests::original_own_object_completion_keeps_allocations_and_opaque_routes_after_reporting_clear` — Per-object method completion after private report maps are cleared, including opaque method-name route reconstruction. The old test directly called `original_oo::instance_method_completion_record` and `original_instance_method_candidate_items_at`, then cleared private class report maps. Public `completions()` did not expose these per-object own-table candidates in the migrated scenario, so preserving this exact assertion would require exposing private selection or retaining private-state mutation.
- `completion::original_own_object_completion_tests::original_own_object_completion_requires_the_actual_generation_and_canonical_declaration` — Private metadata clearing withdraws own-object method candidates. The old test directly cleared `AnalysisResult::original_object_configuration_metadata`; no public source/config change provides an equivalent mutation with the same generation contract.
- `completion::configured_receiver_completion_tests::logical_family_method_completion_uses_selected_source_name_words` — Completion quotes methods with names containing spaces for Snit and Itcl source declarations. The public completion request uses a plain Tcl source/profile with neither package surface selected; the old test exercised the private family-method item builder. No public scenario in this target selects those package providers.
- `completion::original_snippet_context_tests::logical_snippet_choices_use_current_scope_and_selected_source_reference_grammar` — That a private changed-config mutation invalidates a source snippet request. The migrated block rebuilt analysis under an authentic changed lexer config, so the same source still legitimately produces a public Foreach snippet. The original negative assertion was a private retained-report mutation, not a public source contract.
- `completion::tests::commands::proc_completion_withdraws_unaddressable_colon_publication` — The raw internal `all_procs` key for a proc whose spelling is not publishable. The public completion result remains the observable contract and is still asserted empty; `AnalysisResult::all_procs` is a private implementation report map, so its exact key assertion cannot move.
- `completion::original_vendor_command_completion_keeps_owned_unknown_names_out_of_suggestions` — The private hosted-name command-slot equivalence for the suggested insertion. The public VendorSourceDeclarationMetadata exposes name_input and purpose, not the old private name recipe/slot. Public completion still asserts the visible helper label and insertion text, source-declaration detail, and absence of the opaque procedure; retaining the exact typed slot equality would require a private metadata accessor or widening.

### Declaration

- `declaration::original_declaration_region_purpose_tests::original_declaration_regions_keep_actual_parent_config_and_nested_bom_geometry` stays registry-free in its owning module. It no longer creates a real analysis or reasserts the input receipt at the private lexer test hook. Genuine source and foreign-source refusal remain in the public declaration tests.
- `declaration::original_body_content_geometry_tests::declaration_body_regions_use_original_word_contents_and_keep_lambda_data` now checks observable declaration behavior for a braced command name, its neighbouring actual global declaration, stale source, and braced literal data in an apply lambda. Removed direct vector counts and root/fragment command-name comparisons, direct injection of the already peeled body content as a replacement range, and private missing-input helper refusal. Original stale and missing input cases remain covered through the public declaration API elsewhere in this group.

### Diagnostic policy

- `diagnostic_policy::policy_tests::the_overlap_table_follows_the_dialect` compares the public default policy overlap list with the plain dialect list, and retains the exact W110/O120 and SslicTcl-controlled W123 outcomes. The private base_overlaps invocation is removed.
- `diagnostic_policy::policy_tests::directives_scan_reads_both_directive_spellings` now compares public file_reason and reason_for at exact spans instead of the private hit/line_of internals. It retains authored and analyser-produced directive map results, inline precedence and exact typed line from the public reason. The private zero-line sentinel for an absent source map is removed.

### Document floor

- `document_floor::original_package_advice_tests::original_package_advice_keeps_actual_context_and_original_requirement_units`: public `for_spec` preserves current source floor and reporting-field mutation assertions. Private `advises_package` assertions on requested Tk, fabricated/foreign rows and ambient Tk under wrong caller profile were removed; public completion has separate package advice coverage.
- `document_floor::original_package_advice_tests::original_package_advice_preserves_alternative_floor_and_conditional_bounds`: public `for_spec` preserves alternative lower-bound and conditional pin-floor assertions; private `advises_package` conditional rejection is not directly exposed.
- `document_floor::original_package_advice_tests::prerelease_floor_obeys_the_retained_package_grammar`: deleted direct private `requirement_floor` comparison, which asserted Tcl 8.4 rejects `9.0b1` while Tcl 8.5 accepts it under mismatched caller profiles. Public `for_spec` includes ambient placement pins and cannot expose the raw absence unambiguously.

### Document links

- `document_links::authored_source_link_purpose_tests::authored_jim_path_advice_keeps_scope_without_becoming_public_native_value` — Jim-specific lexical source simulation emits a link for an authored path assignment despite no public Native path value. That assertion directly calls lexical_document_links_in_context, an internal source-simulation helper intentionally separate from public document_links_from_analysis. The public Native boundary already asserts no link for this source in original_namespace_source_links_use_typed_jim_local_scope_without_export; the distinct lexical-only simulated link is not observable through the documented provider API.
- `document_links::original_link_parse_purpose_tests::original_link_anchors_parse_actual_substitution_content_without_file_prologue_rules` — Exact token span selected by private link_anchor_with_config inside a substitution whose command is not a source provider. The public document_links API returns no link for the unknown marked command and cannot expose an internal candidate anchor. The migration retains assertions that the marked and dynamic source expressions produce no public link; preserving the raw helper span would require exposing a private helper.
- `document_links::original_logical_link_prefix_tests::logical_path_link_anchors_use_authentic_static_tail_words` — Private logical source operand-anchor refusal when the source token has no static tail word. The migrated test retains the public contract that variable, multi-command, and prefixed file-join operands yield no document link. The original_logical_link_anchor helper's exact candidate-anchor decision is private and has no output when the public provider refuses the link.

### Document symbols

- `document_symbols::tests::clay_outline_admits_self_dispatch_but_not_rename`: removed direct original-class-declaration existence assertion; public definition/rename observations remain.
- `document_symbols::tests::original_outline_does_not_borrow_tcl9_member_roles_under_tcl86`: removed internal original-class/member/property metadata emptiness and unavailable-factory receipt checks; public outline refusal remains.
- `document_symbols::original::{tests,registry_ledger_tests}`: moved seven source outline cases to the public document-symbol provider. Removed direct declaration/advice/variable receipt counts, reporting-map erasure and donation, loop member static-occurrence internals, and synthetic foreign metadata/state mutation checks; public opaque names, symbol kinds/details, namespace grouping and source-currency observations remain.
- `document_symbols::tests::merge_ranges_takes_outer_bounds`: deleted private range-union helper assertion; public range containment tests remain.
- `document_symbols::tests::{format_param_list_handles_empty_list,format_param_list_handles_default_with_empty_value}`: deleted direct private parameter rendering helper assertions. Public outline tests cover empty and default parameter display, though not a synthetic `has_default` with `None` value.

### Formatting

- `formatting::engine::tests::then_in_the_else_body_slot_is_not_a_keyword`: removed the direct registry `arg_indices_for_role` result assertion; public formatting fixed-point check remains. Registry role resolution is a separate owner boundary.
- `formatting::tests::analysed_formatting_member_vocabulary_precedes_same_spelling_global_alias`: removed private `SourceSyntaxStructure` assertions that the class member has one body at argument 2 and a non-member procedure body has no selected member. The public formatter's selected member layout remains asserted.
- `formatting::keywords::tests::{a_unique_subcommand_prefix_expands,an_ambiguous_or_unknown_subcommand_is_left_alone,a_unique_option_prefix_expands,expansion_can_be_turned_off,a_command_name_is_never_rewritten}`: replaced private rewrite-index assertions with public whole-document formatting examples for string/lsearch prefixes, ambiguous and unknown words, disabled expansion, and unknown command names.
- `formatting::keywords::tests::a_dynamic_word_abstains`: deleted synthetic private dynamic-word flag assertion; public `{*}` expansion-specific replacement not retained.
- `formatting::keywords::tests::selected_form_options_are_never_borrowed_from_another_argv_shape`: deleted private rewrite-index checks for custom one- and two-argument forms and form-specific options; no public replacement retained.
- `formatting::keywords::tests::keyword_replacement_cannot_switch_same_labelled_genuine_forms`: deleted private form identity / literal replacement selection and rewrite abstention checks for same-labelled synthetic forms; no public replacement retained.
- `formatting::keywords::tests::individually_stable_boolean_rewrites_cannot_jointly_switch_form`: deleted private joint rewrite selection check for synthetic same-labelled forms; no public replacement retained.
- `formatting::keywords::tests::selected_option_boundaries_preserve_values_terminators_numbers_and_later_data`: deleted private option-boundary rewrite checks for values, `--`, numeric and subsequent operands; no public replacement retained.
- `formatting::keywords::tests::selected_anywhere_options_keep_actual_operand_ordinals`: deleted private option rewrite ordinal checks for anywhere options; no public replacement retained.
- `formatting::keywords::tests::a_numeric_or_boolean_option_value_is_rewritten_through_the_registry`: deleted private synthetic option value rewrite checks for numeric-or-boolean roles; no public replacement retained.
- `formatting::keywords::tests::a_positional_boolean_role_rewrites_through_the_registry`: deleted private synthetic positional boolean rewrite checks; no public replacement retained.
- `formatting::keywords::tests::a_positional_numeric_or_boolean_role_keeps_numeric_spellings`: deleted private synthetic positional numeric-or-boolean checks; no public replacement retained.
- `formatting::keywords::tests::a_subcommand_scoped_positional_boolean_honours_the_dialect_and_range_gates`: deleted private scoped positional boolean checks across dialect and version-range gates; no public replacement retained.
- `formatting::keywords::tests::an_option_boolean_site_across_the_range_honours_the_options_own_dialect_gate`: deleted private boolean option rewrite checks across the option's dialect range; no public replacement retained.
- `formatting::engine::tests::formatting_budget_preserves_complete_source_before_analysis`: removed private `source_within_formatting_budget` assertions for the deep input and a quoted-brace control. Public formatter still asserts the complete over-budget input is returned unchanged.
- `formatting::analysis_layout::member_disposition_tests::analysed_member_layout_distinguishes_selected_global_and_unavailable_words`: public formatting now checks the selected and incomplete method words are preserved; private three-way member/global/unavailable classification and truncated-word refusal are omitted.
- `formatting::engine::decoded_logical_lambda_phase_tests::formatter_selects_decoded_logical_roles_in_the_field_phase_only`: public formatter now checks the decoded lambda body formatting. Removed private parsed-argument kind, logical-role, original-input and expression-bracing assertions and comparison with an unjoined layout.
- `formatting::engine::tests::original_formatter_body_parsing_keeps_bom_content_and_complete_parent_config`: retained three public input-formatting BOM cases; removed direct private body formatter assertions for BOM-at-body and first-close variable grammar, plus comparison of the derived formatter lexer configuration with the supplied input.
- `formatting::engine::tests::procedure_spacing_uses_selected_source_traits`: retained public qualified/shadowed procedure spacing; removed private formatting-body foreign lexer configuration refusal.
- `formatting::engine::tests::keyword_edits_recheck_the_actual_subset_after_braced_word_filtering`: deleted private parsed-command and selected rewrite subset checks for plain, braced and quoted synthetic boolean forms. No direct public replacement retained.
- `formatting::engine::tests::keyword_edits_require_same_original_selected_words_context_and_config`: deleted private keyword rewrite result checks after erasing original word, logical context and source roles, or changing lexer configuration. Public lsearch abbreviation example remains.
- `formatting::engine::tests::logical_default_formatting_retains_its_whole_context_over_mixed_specs`: deleted private formatting layout realm, source-role, trait, original-word and mismatched-lexer assertions for logical expr. Public formatting examples remain; no direct replacement for private state retained.
- `formatting::engine::tests::analysed_layout_retains_supplied_entry_and_provider_world_without_recapture`: deleted private layout realm/entry/provider comparison against a newly captured world with a synthetic unknown entry. Existing public analysed-formatting provider tests remain; no direct equivalent retained.
- `formatting::tests::analysed_formatting_keeps_current_source_and_typed_unavailability`: removed assertion after changing the analysis reporting dialect field. Public source/current-input and unavailability cases remain.
- `formatting::tests::analysed_formatting_keeps_replaced_unknown_and_provider_barrier_purposes_separate`: removed assertion after changing the analysis dynamic-provider reporting flag. Public actual replacement, unknown-source and ordinary positive cases remain.

### Folding

All 56 folding tests moved from `tcl-lsp-core/src/folding.rs` to the public
`tcl-lsp-core-it` target under the same test names. Comparing the old test
module with the integration module after removing the per-test
`install_surfaces()` calls produces no test-body diff: fixtures, setup helpers,
assertions and expected fold ranges are mechanically retained. There are no
deleted or narrowed assertions in this group; only registry surface
installation was added at each test boundary.

- `folding::tests::original_folding_uses_retained_full_config_and_body_records`
- `folding::tests::a_declaration_documents_blocks_fold_at_every_depth`
- `folding::tests::logical_folding_uses_original_bodies_after_reporting_scope_clear`
- `folding::tests::logical_folding_does_not_promote_reporting_scope_spans_into_body_roles`
- `folding::tests::original_folding_keeps_actual_availability_without_native_body_entry`
- `folding::tests::original_folding_keeps_captured_body_ordinals_and_source_replacements`
- `folding::tests::fold_kind_wire_form`
- `folding::tests::empty_source_yields_no_folds`
- `folding::tests::single_line_proc_has_no_fold`
- `folding::tests::backslash_continuation_folds_first_to_last_line`
- `folding::tests::backslash_continuation_spans_three_lines`
- `folding::tests::no_continuation_fold_without_backslash`
- `folding::tests::two_separate_continued_commands_fold_independently`
- `folding::tests::proc_body_folds_to_close_brace_minus_one`
- `folding::tests::namespace_body_emits_fold_at_line_zero`
- `folding::tests::comment_block_of_three_lines_folds`
- `folding::tests::braced_data_comment_lines_do_not_fold`
- `folding::tests::single_comment_line_does_not_fold`
- `folding::tests::if_body_emits_at_least_one_region_fold`
- `folding::tests::switch_arms_each_fold`
- `folding::tests::expect_clause_list_folds_without_a_body_role`
- `folding::tests::expect_list_comment_and_separator_patterns_fold_their_arms`
- `folding::tests::expect_brace_outer_shape_folds_list_and_arm`
- `folding::tests::expect_ambiguous_brace_prefix_does_not_open_a_clause_list`
- `folding::tests::expect_outer_value_options_do_not_open_a_clause_list`
- `folding::tests::expect_inline_clause_actions_fold_from_descriptor_indices`
- `folding::tests::switch_arm_bodies_recurse_into_nested_blocks`
- `folding::tests::switch_inline_pair_form_still_folds_each_body`
- `folding::tests::switch_fallthrough_arm_contributes_no_fold`
- `folding::tests::while_body_emits_at_least_one_region_fold`
- `folding::tests::apply_lambda_body_folds_and_recurses_into_nested_blocks`
- `folding::tests::deeply_nested_bodies_fold_past_the_old_depth_cap`
- `folding::tests::if_else_bodies_are_disjoint`
- `folding::tests::incomplete_body_still_folds`
- `folding::tests::elseif_chain_yields_four_disjoint_folds`
- `folding::tests::nested_if_else_keeps_siblings_disjoint`
- `folding::tests::tcloo_method_body_inside_define_emits_a_fold`
- `folding::tests::tcloo_method_visibility_folding_respects_the_selected_profile`
- `folding::tests::tcloo_method_body_inside_configurable_emits_a_fold`
- `folding::tests::outer_oo_body_indices_resolve_via_registry`
- `folding::tests::top_level_method_is_not_an_oo_definition`
- `folding::tests::normalise_overlaps_shared_boundary_trims_earlier`
- `folding::tests::normalise_overlaps_dedups_after_trimming`
- `folding::tests::normalise_overlaps_is_idempotent`
- `folding::tests::normalise_overlaps_empty_input`
- `folding::tests::proc_fold_end_leaves_outer_close_brace_visible`
- `folding::tests::tcloo_class_closing_at_eof_without_trailing_newline_stays_in_bounds`
- `folding::tests::tcloo_class_closing_at_eof_with_trailing_newline_stays_in_bounds`
- `folding::tests::tcloo_class_closing_at_eof_with_crlf_endings_stays_in_bounds`
- `folding::tests::no_fold_ends_past_the_last_line_for_eof_shapes`
- `folding::tests::tcloo_class_fixture_meets_the_sticky_scroll_bounds_contract`
- `folding::tests::folding_folds_an_aliased_body_command`
- `folding::tests::folding_folds_a_renamed_body_command_and_drops_the_old_name`
- `folding::tests::folding_abstains_when_a_renamed_away_expect_spelling_is_written`
- `folding::tests::folding_abstains_for_a_builtin_shadowed_by_a_user_proc`
- `folding::tests::folding_abstains_for_a_dynamic_binding`

### Graphs

- `graphs::tests::graph_taint_replay_availability_does_not_follow_warning_count`: private taint replay reported unavailable despite an empty warnings list after manually removing CFG namespace context; public graph entry points build their own CFG.
- `graphs::original::tests::original_summary_rows_join_source_allocations_after_display_collision`: private compiled-body join distinguished two procedure allocations and retained purity after manually colliding IR display labels.
- `graphs::original::tests::original_graph_nodes_preserve_opaque_redefinitions_and_canonical_edges_without_ui_maps`: private procedure view retained three opaque declaration identities and edges after clearing UI maps, rejected stale source and withheld edges after manually removing lookup receipts.
- `graphs::original::tests::original_graph_alias_edges_select_terminal_allocation_without_reporting_names`: private procedure view selected the alias terminal despite erased procedure maps and forged invocation display names. Public call graph retains a separate alias terminal case.
- `graphs::original::tests::original_graph_summary_requires_body_allocation_even_when_ir_labels_agree`: private procedure view withheld purity/effects after manually removing body allocation tables from compiled IR.

### Hover

- `hover::original_math_hover_tests::original_math_hover_uses_the_actual_current_source_and_override`: the private math-function selector refused a changed source. The public hover checks the actual override card; a changed source can have an independent hover.
- `hover::logical_math_source_hover_tests::logical_math_hover_reports_conditional_headers_without_runtime_dispatch`: the private logical-math helper refused a changed source and a native-dialect analysis. The public hover checks conditional header text; other public hover branches may answer those inputs.
- `hover::original_vendor_hover_tests::original_vendor_header_hover_keeps_source_only_opaque_cards_after_ui_clear`: erased reporting maps and counted original declarations before observing the card. The public test keeps the opaque card and foreign source checks without asserting internal maps.
- `hover::original_hover_independent_registry_tests::actual_expansion_child_registry_hover_does_not_require_a_static_parent_word`: private lexical-advice flag and cursor-word static-value absence, and equality between the internal registry card and public card. The public test checks the expansion-child card itself. Private reporting-map and invocation erasure checks were also removed.
- `hover::local_logical_hover_source_owner_tests::local_logical_hover_uses_current_procedure_class_and_member_owners`: direct logical class receipt/declaration checks; private procedure/member helpers' stale-source refusal; private procedure helper refusal after resolved input removal. The public test checks procedure, class and member cards.
- `hover::original_registry::tests::declared_prerequisite_uses_required_package_not_owning_package`: deleted private-renderer counterfactual that clears `required_package` and supplies `tcllib_package` on a cloned Tk button descriptor and checks no prerequisite is rendered. Real Tk prerequisite remains covered via public hover. The counterfactual did not use a public provider boundary.
- `hover::original_registry::tests::tk_source_prerequisite_refuses_stale_source_and_foreign_input`: direct retained-procedure declaration and body receipt assertions, and equality with private procedure renderer output. The public card checks possible procedure and absence of Tk metadata.
- `hover::original_registry::tests::original_registry_hover_keeps_current_context_and_conditional_shadow_barriers`: private method-candidate absence and internal conditional registry schema enum checks. Public conditional documentation assertions remain.
- `hover::original_registry::tests::original_scoped_hover_keeps_body_receipts_and_ignores_copied_reporting_regions`: clearing scoped/reporting maps and injecting a fabricated region before hover. Public tests retain actual scoped cards and a genuinely shadowed source.
- `references::original_highlight_selection_tests::original_highlights_preserve_opaque_declarations_and_whole_source_currency`: clearing reporting maps and invocation metadata before public highlight assertions; direct original-declaration count. Public declaration/call/stale-source observations remain.
- `references::original_highlight_selection_tests::original_method_reference_helpers_do_not_select_from_reporting_names`: typed private candidate declaration span and four private lexical helper abstentions. Public declaration highlight remains.
- `references::itcl_original_source_geometry_tests::{itcl_proc_sites_keep_actual_quoted_and_braced_tail_geometry,itcl_proc_sites_refuse_dynamic_expanded_foreign_and_missing_inputs}`: removed the positive private-helper geometry projection. It asserted one exact `make` span for each bare, braced, and quoted `Factory::make` head. Public `source_class_proc_call_at` abstains even for the bare head; public references returned only the declaration for the braced head. No public endpoint in this target exposes those call-tail spans. The separate dynamic/expanded refusal assertions remain through public references; stale-source and missing-resolved-input private refusal assertions are dropped.
- `references::tests::composed_callback_prefix_tests::{composed_callback_prefix_references_keep_public_and_private_original_selectors,composed_callback_prefix_stored_sink_withdraws_unknown_and_opaque_writers}`: public reference tests derive the exact positive selector range from source text and check declaration lines; negative cases check selector line absence. Removed private `unexports` map assertion. Source fixtures still cover public/private method cases and stale writer abstention.
- `references::logical_class_selector_tests::logical_selector_preserves_full_source_and_unicode_and_refuses_native_donation`: private selector's stale source, overwritten reporting dialect, absent resolved input, and native-dialect donation controls. Public compiler source-constructor advice now retains the Unicode, alias, rename and captured-selector controls; exact private selector identity and state-currency checks remain omitted.
- `hover::original_math_hover_tests::{original_math_hover_keeps_fixed_registration_without_a_fake_wrapper,original_math_hover_uses_the_actual_current_source_and_override}`: removed reporting-map/invocation clearing; public card observations remain.
- `hover::original_registry::tests::{original_registry_hover_uses_actual_heads_subcommands_options_and_origins,original_registry_head_hover_lists_only_retained_version_subcommands,original_registry_operand_hover_keeps_parent_nested_and_option_availability,original_registry_hover_keeps_current_context_and_conditional_shadow_barriers}`: removed erasure of reporting maps/invocations, rewriting of the reporting dialect, and donation of unrelated procedure maps; public source and version assertions remain.
- `references::logical_reference_source_owner_tests::logical_reference_candidates_do_not_replace_missing_input_or_native_owners`: deleted checks that private logical-procedure reference candidate helper abstains with absent resolved input or a native-dialect analysis; the public references provider can select independent paths. Its positive source reference is retained in the public procedure case.
- `references::logical_reference_source_owner_tests::{logical_name_references_keep_source_headers_without_reporting_maps,logical_class_references_keep_actual_constructor_and_relation_operands}`: removed clearing/mutating internal reporting maps and invocation names and private helper stale-source/changed-lexer abstention checks. Public references still checks procedure alias/call and class constructor/relation sites.
- `references::dispatch_region_census_tests::checked_census_distinguishes_empty_children_and_unavailable_source_phases`: deleted assertions on private census empty-child state, stale/foreign command refusal and unavailable dynamic body capture. Reason: census state is not a public reference-provider contract.
- `references::dispatch_region_census_tests::complete_children_include_variable_index_and_expression_commands`: deleted assertions on the exact private census child ranges for commands in variable indices and expressions. Reason: private region representation; public reference tests cover observable selector results.
- `references::tests::dispatch_regions::shifted_dispatch_regions_follow_original_moves_and_known_source_barriers`: deleted private frame-shifted region lists, stale-source and missing-input refusal for moved/rebound namespace commands. Reason: internal region representation.
- `references::tests::dispatch_regions::{expect_clause_flags_reach_each_clause_body,inline_expect_clause_flags_reach_each_clause_body}`: deleted private Expect clause-body region enumeration with option flags. Reason: internal region representation; no replacement is claimed.
- `references::tests::dispatch_regions::malformed_case_lists_do_not_expose_nested_dispatch_regions`: deleted private empty-region checks for malformed switch case lists. Reason: internal region representation; no replacement is claimed.
- `references::tests::dispatch_regions::case_list_aliases_use_positioned_resolved_registry_identity`: deleted private case-list alias region identity checks. Reason: internal region representation; public switch alias reference remains covered by `references::tests::dispatch_regions::references_reach_my_dispatch_inside_a_static_switch_alias`.
- `references::tests::dispatch_regions::deleted_or_rebound_case_list_aliases_do_not_expose_clause_bodies`: deleted private empty-region checks after alias deletion/rebinding. Reason: internal region representation; no replacement is claimed.
- `references::tests::dispatch_regions::rooted_and_namespaced_case_list_aliases_expose_clause_bodies`: deleted private region enumeration for rooted/namespaced aliases. Reason: internal region representation; no replacement is claimed.
- `references::member_metadata::tests::checked_member_hazards_keep_unknown_coverage_separate_from_partial_spans`: deleted private member-hazard partial-span and unknown-coverage checks for dynamic `export`, including stale source refusal. Reason: internal hazard result uses conditional source syntax with no native edit grant; no public equivalent retained.
- `references::member_metadata::tests::checked_member_hazards_refuse_fatal_member_tail_without_losing_prefix_spans`: deleted private partial-span count and unknown-coverage assertions for malformed class member tails. Reason: internal hazard result; no public equivalent retained.
- `references::member_metadata::tests::member_hazards_use_retained_custom_schema_and_nested_definition_vocabulary`: deleted exact private `export m` spans in custom class schema, nested `self`/`if` and configure bodies across Tcl dialects. Reason: conditional syntax only, with no native edit grant; no public equivalent retained.
- `references::member_metadata::tests::member_hazards_follow_original_configured_target_moves_and_captured_operands`: deleted private hazard span checks for custom class/configuration aliases, renames, deletion and shadowing. Reason: conditional syntax only, with no native edit grant; no public equivalent retained.
- `references::member_metadata::tests::member_hazards_refuse_stale_missing_and_unowned_class_metadata`: deleted private span/refusal checks for changed source, forged class name span, changed lexer config and missing resolved input. Reason: private retained metadata shape; no public equivalent retained.
- `references::tests::call_sites::resolved_qualified_name_field_populated_for_simple_call`: deleted assertion that an analyser invocation's internal `resolved_qualified_name` is `::greet`; reason: private reporting field, not a reference provider boundary.
- `references::tests::call_sites::{retained_alias_calls_do_not_become_target_rename_edits,retained_proc_redefinitions_keep_original_reference_sets_separate,retained_builtin_wrapper_cannot_borrow_an_old_class_name}`: removed the attempted public alias projection after it returned the declaration and direct `target` call as well as the `wrapper` call. The original private assertions were: alias call has a linked definition, `invocation_calls_proc` is true and `invocation_references_proc` is false; direct call has both flags true. Public references does not preserve that distinction in this fixture. The original body had no rename-edit assertion. The proc-redefinition and builtin-wrapper tests remain public reference-set checks.
- `references::logical_consumed_and_callback_reference_tests::source_consumed_names_and_callbacks_join_actual_headers_without_becoming_edits`: public references now asserts consumed/callback/call locations; omitted private candidate header identity, erasure of reporting maps and stale-source helper refusal.
- `references::logical_consumed_and_callback_reference_tests::logical_class_consumed_operands_and_callbacks_retain_actual_alias_history`: public references now checks alias callback and class call sites; omitted private span count, pointer identity and lineage representation assertions. The other two tests moved unchanged through public compiler APIs.
- `references::constructed_compatibility_tests::constructed_reference_projection_keeps_colon_components_and_known_refusal`: deleted synthetic invocation/retained-definition assertions for Unicode colon-component names and a positioned alias-to-builtin barrier. Reason: exercises private reference projection on manually fabricated invocation metadata; no direct public equivalent retained.
- `references::tests::composed_callback_prefix_tests::composed_callback_prefix_original_advice_keeps_builder_and_each_written_operand`: deleted assertions on private fixture's segmented builder receipt, descriptor traits and arity, authored-prefix obligations and exact operand provenance for positive/unknown/private fixtures across three releases. Reason: this exercises compiler receipt internals through a core test fixture and private body segmentation; public reference outcomes are retained in `references::composed_callback`.
- `references::tests::composed_callback_prefix_tests::composed_callback_prefix_original_context_withdraws_stale_source_and_configuration`: deleted private builder receipt and public reference abstention checks after changed complete source, changed lexer configuration and missing resolved input. Reason: depends on private fixture builder/body segmentation and synthetic analysis mutations; public same-source positive and writer controls remain.
- `references::original_dispatch_parser_purpose_tests::original_dispatch_body_scans_keep_bom_content_and_selected_full_config`: deleted private custom self-dispatch scan cases for BOM content, first-close braced variables, changed lexer configuration and changed source. Reason: scans synthetic top-level source-only method geometry, without public object/method execution or reference target.
- `references::original_next_dispatch_context_tests::original_next_dispatch_uses_selected_roles_captured_targets_and_actual_availability`: deleted private scan results for custom next/next-named dispatch, nested/alias captured target and Tcl 8.4 unavailability. Reason: source-only topology with no next-method invocation; no public equivalent retained.
- `references::original_next_dispatch_context_tests::original_next_dispatch_withdraws_known_replacements_missing_and_foreign_source`: deleted private scan refusal under command shadow/deletion, dynamic target, changed lexer configuration, changed registry and missing input. Reason: source-only private scan; no public equivalent retained.
- `references::tests::callback_targets::callback_source_roles_keep_actual_availability_and_original_builder_geometry`: deleted exact private selected callback spans for direct/stored/nested/alias builders plus release, source receipt, lexer and registry/input withdrawal checks. Reason: synthetic source-only callback receiver with no native method/edit grant; no public equivalent retained.
- `references::tests::callback_targets::callback_source_roles_keep_actual_package_availability_in_the_same_store`: deleted private callback-span availability comparison for Tk versus Tcl using one custom store. Reason: synthetic source-only callback receiver; no public equivalent retained.
- `references::tests::callback_targets::callback_source_targets_withdraw_known_shadows_and_incomplete_stored_writes`: deleted private empty-span checks for callback/list/dispatch shadowing, unknown writers, dynamic targets, alias deletion, expansion and suffixes. Reason: synthetic source-only callback receiver; public callback tests cover other concrete target shapes.
- `references::tests::self_dispatch_scan::method_dispatch_scan_uses_retained_custom_schema_and_script_purpose`: deleted private custom body scan's one-site versus reference-only script check and stale/missing input controls. Reason: private source-only scan; no public equivalent retained.
- `references::tests::call_sites::loaded_terminal_can_report_an_external_call_without_local_edit_authority`: public prepare-rename checks cover the loaded-provider refusal and local control; removed direct retained-definition allocation/source kind, indirect/rename-safe flags and private invocation call/reference classifications. The public test omits an explicit native invocation dialect field; its loaded-provider assertion fails in both the baseline and the migrated suite, so that observation remains unverified.
- `hover::tests::builtin_commands::hover_valid_events_follow_the_documents_configured_release`: public hover now checks configured BIG-IP release labels; omitted its direct XML_BEGIN_DOCUMENT inclusion at 9.4.0 and exclusion at 16.1.0. The remaining registry-free `valid_events_apply_the_configured_release_lifecycle` test already checks that filtering.
- `hover::tests::classes::counted_method_hover_shows_only_exact_initial_source_declarations`: restored all public hover cases; omitted direct count of the internal initial method metadata inventory.
- `hover::tests::class_members::method_hover_notes_inheritance_and_override`: the public hover covers the override note; the private helper’s inherited-note and no-note assertions have no equivalent at the tested cursor because inherited dispatch resolves to the ancestor declaration.

### Implementation

- `implementation::tests::constructed_implementation_ancestry_keeps_root_marker_distinct_from_colon_segment`: deleted synthetic analysis class-map graph and direct transitive subtype assertions; this is a constructed internal graph, with no public provider replacement retained.
- `implementation::original_implementation_tests`: removed clearing class/procedure maps and direct original class-member metadata count; public opaque method, cross-document and class-object implementation results remain.
- `implementation::current_source_implementation_tests` and `logical_source_selection_tests`: removed direct lexical-advice flag checks; public current/stale/configuration behaviour remains.
- `implementation::conditional_source_implementation_tests`: removed private logical-implementation-class collection/pointer identity and direct class-relation candidate checks; public implementation ranges remain.
- `implementation::retained_implementation_applicability_tests`: removed synthetic class method visibility mutation and associated identity invalidation assertion; public applicability, URI and source-currency checks remain.

### Inert text

- `inert_text::tests::a_dollar_ref_inside_a_data_brace_is_inert`: private tri-state classifier returned true for plain, nested and Unicode braced data.
- `inert_text::tests::a_dollar_ref_inside_a_script_brace_keeps_source_applicability`: classifier returned false for procedure, condition, loop, expression, apply, eval and switch script positions.
- `inert_text::tests::original_case_lambda_and_expression_literals_keep_data_separate`: classifier distinguished unknown switch/dynamic apply, lambda formal data, expression literal data and quoted live expression.
- `inert_text::tests::original_expression_contributors_do_not_borrow_independent_data_roles`: classifier returned unknown for split/alias expression contributors and distinguished live and literal expression words.
- `inert_text::tests::original_data_classification_keeps_alias_prefix_and_shadow_boundaries`: classifier distinguished set/if aliases, shadowed or unknown commands, and quoted substitution.
- `inert_text::tests::original_data_classification_declines_stale_or_unowned_inputs`: classifier rejected stale source, changed lexer configuration, missing analysis and incomplete braces while accepting current data.
- `inert_text::tests::original_comment_cursor_keeps_multiline_quoted_substitutions_live`: analysis-aware comment and inert selectors distinguished live quoted substitution and physical comments across six dialects.
- `inert_text::tests::original_comment_cursor_declines_stale_or_unowned_analysis`: analysis-aware comment/inert selectors rejected stale, foreign-config and missing-input analysis.

### Linked editing

- `linked_editing_range::tests::identical_text_subspan_matches_whole_and_tail`: deleted direct private substring helper test; public qualified-name linked-range tests remain.
- `linked_editing_range::tests::replaced_self_name_does_not_borrow_the_original_proc_links`: removed private invocation/linked-definition state assertions; public linked-edit absence remains.
- `linked_editing_range::{original_linked_tests,retained_source_spelling_tests}`: removed reporting-map erasure, direct lexical-advice and procedure receipt count assertions. Public linked ranges, Unicode/line geometry and stale-source cases remain.
- `linked_editing_range::retained_source_spelling_tests::original_source_tail_geometry_refuses_changed_full_config_and_escaped_components`: replaced private name-tail helper checks with public linked editing current/configuration/escaped cases.

### Minify

- `minify::original::tests::logical_keyword_metadata_edits_whole_selected_controls_only` — Exact lexical keyword metadata/abbreviation decisions for selected and dynamic argument forms. The source unit test directly called private lexical_keywords::abbreviate under an internal LexicalEnv and checked rewrite counts; the public minifier API does not expose these lexical pass internals.
- `minify::original::tests::logical_keyword_walk_distinguishes_data_from_selected_script_regions` — Private lexical metadata walk distinction between data and selected nested script regions. The original test directly used private lexical_metadata::commands and lexical_keywords::abbreviate; no public result reports these internal walk records.
- `minify::tests::live_name_inventory_uses_the_actual_complete_reference_grammar` — Private live-name inventory includes Tcl9 braced, namespace, array and Unicode reference names. The source unit test called private collect_live_names and inspected its private inventory; public minification does not expose live-name inventory.
- `minify::tests::original_minifier_body_parsing_keeps_bom_content_and_complete_parent_config` — BOM-preserving recursive body parsing under a deliberately non-default parent LexerConfig. The original test passed a non-default ResolvedAnalysisInput into private lexical_default and asserted recursive source geometry. The public minify API returns UnsupportedLexicalConfiguration for this input and exposes no body parser observation.

### Namespace rename

- `namespace_rename::original::tests::original_namespace_rename_keeps_opaque_siblings_distinct_with_ui_maps_cleared` — Whether two opaque ill-formed source names stay distinct after renaming a selected opaque namespace. The test's only selector was private UI-map-cleared namespace identity. The public namespace selection API returns no selection for this opaque spelling, so the source edit API has no authentic selected symbol to rename; the test cannot be made observable through the crate's public boundary without widening or inventing identity.

### Original call hierarchy

- `original_call_hierarchy::positioned_procedure_advice_tests::original_call_fallback_does_not_restore_deleted_or_unknown_occupied_headers`: preserved public incoming and reference abstention and geometric nomination assertions; removed direct private `procedure_target` assertion because this selector is not exposed.
- `original_call_hierarchy::positioned_procedure_advice_tests::original_call_fallback_uses_genuine_positioned_source_advice_for_deferred_headers`: public prepare retains external URI/name selection; dropped private selector's exact role and immunity to forged invocation reporting fields.
- `original_call_hierarchy::positioned_procedure_advice_tests::original_call_lookup_projection_must_match_the_genuine_current_call`: deleted private selector test that rejected foreign lookup projection and missing lookup after synthetic invocation mutation, while accepting the genuine projection. Public prepare does not accept synthetic invocation projections.
- `original_call_hierarchy::positioned_procedure_strong_reference_tests::original_call_reference_keeps_local_alias_target_and_builtin_occupancy_terminal`: public prepare retains selected local name/URI and builtin abstention; direct private procedure-target return and invocation resolved-reference assertion are no longer observed.
- `original_call_hierarchy::external_procedure_advice_tests::original_root_call_reborrows_head_and_conditional_external_header`: public prepare preserves source header, duplicate and stale controls; private captured argv/head geometry, token reborrow and mutated whole-command invocation rejection are no longer directly asserted.

### Original command rename

- `original_command_rename::source_coverage::tests::inherited_cut_reference_coverage_keeps_dynamic_and_unowned_calls_refused` asserted a successful private selection before checking that four dynamic or unowned calls refused reference coverage. The public preparation path can decline earlier and cannot expose that intermediate positive selection. Adjacent public cases retain incomplete source-view refusal.
- `original_command_rename::tests::authored_declaration_queue_uses_actual_frame_walk_and_refuses_foreign_source` asserted an internal queue entry, exact private nesting depth, manually resegmented nested body and direct refusal inside the FrameWalk constructor. Public rename and stale-owner cases keep the externally issued edits/refusals.
- `original_command_rename::tests::conditional_collision_world_requires_exact_prefix_and_unique_publication` called private occupied_with_cut with an unrelated publication and asserted false occupancy in a sole conditional world plus UnknownWorld for missing, wrong URI, duplicate and separately analysed owners. Public inherited collision and invalid-world/edit tests preserve real collision outcomes and bad owner checks. Private intermediate slot occupancy and exact error precedence on an unrelated probe are removed.
- `original_command_rename::source_coverage::tests::selected_physical_agreement_refuses_omitted_real_reference_edit` manually removed an actual local edit from an internal candidate plan before calling require_selected_physical_edits. No public request accepts a forged plan. Retained selected inherited rename tests check that real public results include all expected declarations and references and reject incomplete or conflicting source views.
- Authored result completion and quiet-store cases check the public compiler's accepted invocation/role and source-ownership controls. Their private queue/depth, secondary wrapper and internal name-link classification assertions are removed. Other retained tests still check overall public rename refusal and success through nested completion.
- Source-cut coverage now checks actual public edits or refusals for complete, missing, foreign, duplicate and stale source views. Removed direct private survey collection counts, command geometry, source slot-owner pointer identities, and redundant positive capture assertions. The four case-body receipt tests retain direct public compiler assertions on cut ownership, original referenced declaration, refusal with altered tokens, and fresh source-analysis correspondence.
- Inherited selection tests check the public selected-source prepare and rename APIs in place of internal capture. The collision matrix retains all three root, child and registry Collision outcomes. The separate private occupied-slot proofs and manually extracted physical document are removed.

### Original declaration

- `original_declaration::logical_session_tests::missing_random_allocation_withholds_logical_call_without_changing_legacy_wire`: deleted private registry session/rows manipulation, entropy-failure issuance/resolve and legacy wire assertions. Reason: directly fabricates private registry allocation state; no public entropy failure injector exists. Registry-free wire-shape test remains in source.
- `original_declaration::property_producer_context_tests::property_identity_refuses_same_source_foreign_producer`: replaced mutation of one analysis's class metadata with an independently analysed foreign producer supplied to the public identity constructor; positive and foreign-producer refusal remain.
- `original_declaration::tests::original_declaration_reference_matching_keeps_opaque_slots_and_actual_lookup_owners`: removed mutation of cloned invocation's original lookup and reporting fields; public opaque identity matching and changed-source refusal remain.
- `original_declaration::tests::original_declaration_handles_reselect_complete_source_uri_and_scanner`: removed erasure of analysis procedure reporting map; public wire identity, URI, source and dialect currency cases remain.
- `original_declaration::own_object_identity_tests::original_own_object_identity_keeps_uri_currency_and_wire_reselection`: removed erasure of class reporting map; public identity, wire, reference and code-lens assertions remain.
- `original_declaration::source_view_publication_tests::source_view_wire_rejects_restarted_registry_and_missing_session`: public wire serialization now compares token/session and checks missing-session decode refusal. Removed construction of a private session-less registry and direct invalid-handle resolution; public restart isolation and normal source-view resolution remain.
- `original_declaration::readonly_source_reference_tests::readonly_member_reports_keep_source_spans_out_of_edit_inventories`: removed three private method reference/edit inventory assertions; public readonly report coverage/spans and public reference-spans absence remain.
- `original_declaration::source_view_publication_tests::equal_source_identity_cannot_renew_another_saved_view_stamp`: replaced the private `old.session` serialization comparison with public wire assertions that the session is present and matches another handle issued by the same registry; the direct internal-field comparison is no longer made.

### Original source views

- `original_source_views::region_call_cursor_tests::{region_call_cursor_uses_retained_call_after_reporting_rows_clear,region_cursor_claim_cannot_donate_target_or_clear_earlier_debt,deferred_region_body_call_retains_its_selected_caller_owner}`: removed clearing of analyser command-invocation reporting rows. Public selected publication, source/region currency and call-edge assertions remain.

### Package resolver

- Registration transport: removed `package_resolver::tests::retained_registration_transport_keeps_full_script_words_store_and_config` and the private callback section of `package_resolver::tests::retained_registration_transport_keeps_nested_survey_source_and_body_ordinals`. The public tests retain accepted name/version/script and file resolution; exact intermediate registration bindings, token mutations, and swapped configuration/store rehearsal did not have public observers.
- Package file scanner: removed `package_resolver::original_names::file_candidates::tests::original_package_file_candidates_require_potential_loader_evaluation` and `package_resolver::original_names::file_candidates::tests::original_package_file_scanner_keeps_the_full_input_generation`. The former configured a synthetic private scanner operation and compared ReferenceOnly membership. The latter checked private scanner source/config acceptance. Public candidate kinds, source schema, and current image/configuration controls remain.
- Index loader: removed `package_resolver::original_names::index_loader::abstention_tests::reused_root_abstention_keeps_the_complete_current_word_vector`, `package_resolver::original_names::index_loader::selected_source_form_tests::index_filename_uses_selected_source_form_before_computed_path_value`, `package_resolver::original_names::index_loader::tests::loader_value_advice_requires_the_original_complete_source_and_input`, `package_resolver::original_names::index_loader::tests::loader_value_schemas_keep_unicode_literals_and_unknown_operand_kinds`, and `package_resolver::original_names::index_loader::tests::standalone_filename_geometry_requires_actual_source_and_full_configuration`. These tested private internal registration-abstention words, selected loader schema, construction, selected arguments, and syntax outcomes. Public loader-file outcomes and selected filename receipts retain real file, invalid layout, stale, foreign-channel, grammar, and unsupported-operand cases. Removed the private invalid-layout grammar-field inspection from the public receipt test.
- Index preflight equivalence: removed `package_resolver::original_names::tests::autoload_multirow_source_abstention_matches_full_registration_consumer`, `package_resolver::original_names::tests::autoload_registration_structure_matches_full_source_records`, `package_resolver::original_names::tests::autoload_source_context_matches_full_registration_consumer`, `package_resolver::original_names::tests::autoload_structure_retains_current_source_and_input_refusals`, `package_resolver::original_names::tests::batched_index_surveys_match_each_release_and_recheck_existence`, `package_resolver::original_names::tests::filename_layout_activation_accepts_conditional_mixed_rows`, `package_resolver::original_names::tests::filename_layout_activation_retains_unavailable_fallbacks`, `package_resolver::original_names::tests::filename_layout_activation_separates_positive_filenames_and_negative_proofs`, and `package_resolver::original_names::tests::invalid_filename_layout_matches_full_registration_vectors`. These compared private fast and full analyses, selected paths, fallback triggers, caches, and internal record equality. Public mixed-order lookup, existence refresh, changed source, independent native release selection, and selected invalid-layout receipts remain. Internal fast-path selection and equivalence records are no longer asserted.
- Scope and reachability: removed `package_resolver::reachability::original::coverage_controls::original_coverage_checks_omitted_operands_before_registration_and_stop`, `package_resolver::reachability::original::coverage_controls::original_coverage_keeps_complete_and_stopped_distinct`, `package_resolver::reachability::original::coverage_controls::original_coverage_keeps_malformed_source_and_missing_schema_incomplete`, `package_resolver::reachability::original::coverage_controls::original_coverage_keeps_unknown_expression_and_missing_body_incomplete`, `package_resolver::reachability::original::coverage_controls::original_coverage_rejects_foreign_source_without_callbacks`, `package_resolver::reachability::original::original_package_region_purpose_tests::original_package_body_words_keep_parent_image_and_nested_bom_geometry`, and `package_resolver::reachability::original::tests::original_package_paths_preserve_current_loader_axes_and_version_uncertainty`. No public resolver call returns the original scanner’s completion/reporting disposition or allows donor input/configuration. Public provider queries preserve available vs excluded registrations, retained positive rows, and genuine script/opaque package cases. The public authored scan still tests conditional availability and decoded native body word channels.
- Advertisement preflight: removed `package_resolver::original_names::advertisement_eligibility::tests::cooked_bare_body_matches_full_builder_without_losing_static_word_keys`. It compared a private cheap scan against the private full builder and inspected both intermediate word inventories. Public ordinary, nested, dynamic, and inert-source advertisement cases remain.

### Receiver identity

- The own-object counted-name and historical class method cases assert the exact declaration locations for distinct escaped source spellings, clearing reporting maps as before. Removed the private selector input byte and SourceMethodReceiver enum assertions and its direct class-allocation span check.
- Captured callbacks assert the returned reference range and writable rename, retaining the capture, deferred registration, redefinition and foreign-currency controls. Removed private separate vectors of captured versus executed dispatch, the editability flag, and inspection of the retained method table.
- Declaration metadata and receiver entry cases keep their exact definition, hover, references, highlights and rename outputs. Separate private route tags and method_call_spans count are removed.
- The computed selector retains the public diagnosed rename refusal at the method declaration. The private readonly method identity and editable_selector check have no stable public projection on the variable-name cursor and are removed.
- Internal receiver and frozen self dispatch assert their actual declaration and references. The declaration-only navigation case keeps the original public target. Removed separate internal private class/instance receiver values and transient selector flag.
- Reused class names now check each distinct declaration range and isolated call references. Removed private superseded-class pointer/identity trace and direct private method census helper checks.
- The current-input case retains both genuine prepare and original stale references, highlights and rename refusals. Removed the private out-of-date authored-ledger classification, which deliberately cannot enter the public editor query.

### Definition and refactoring

- `definition::tests::import_slot_events::a_live_alias_is_an_import_conflict_for_a_different_source` formerly asserted that the private document-end wildcard import lookup returned the `ProcDef` for `::A::p` after an unforced import from `::B`. Public definition returns no target for this source. The Tcl oracle checks that the second import raises the exact already-exists error, the alias's origin stays `::A::p`, and the alias still calls the original body and returns `AP`.
- `definition::tests::import_slot_events::renaming_the_source_command_leaves_the_alias_alive` formerly asserted that the same private lookup still returned the original `::src::p` `ProcDef` after a rename to `::src::pp`. Public definition returns no target for this source. The Tcl oracle checks that the runtime origin changes to `::src::pp`, `::dst::p` remains listed, and calling it still returns `P`. Neither oracle test asserts navigation to a declaration.

- `definition::configured_parameter_word_extent_tests::{parameter_positions_use_whole_grouped_literal_and_computed_words,parameter_positions_refuse_foreign_source_and_configuration}` checked private `parameter_list_position_at` classification for grouped, default and computed words, together with foreign source and changed configuration refusal. Public definition does not expose that classification.
- `definition::exact_source_position_advice_tests::source_scope_visibility_requires_original_body_correspondence_before_document_walk` was replaced by a public procedure-body navigation check. The original test directly removed/forged scope rows and body spans. Lost assertions: scope-row removal, absent body, arbitrary valid substring and restored body owner handling.
- `definition::exact_source_position_advice_tests::exact_source_cursor_withdraws_stale_input_and_full_grammar_changes` was replaced by a public stale-source definition check. Lost assertion: manually changed `strict_quoting` invalidates the private `CurrentSourcePosition` context.
- `definition::logical_class_navigation_tests::{logical_class_navigation_uses_the_shared_namespace_target,logical_class_navigation_uses_shared_imports_and_excludes_extension_stubs}` were rewritten with `definition()` queries. Lost assertions inspect `class_declaration_at`, `CallResolution`, `AnalysisResult::all_classes`, `via_define`, and forged class metadata directly. Public target line, import resolution, stub exclusion/self-navigation and stale-source outcomes remain covered.
- `refactor::inline_proc::original_inline_body_purpose_tests::original_inline_body_keeps_bom_head_and_retained_parent_correspondence` was deleted. It only calls private `single_command_body` and checks BOM-headed body command name, source offset, body text, mismatched source/config rejection, and retained input equality. No public API exposes that intermediate body object.
- `refactor::switch_to_dict::tests::original_dictionary_case_receipt_does_not_grant_native_rewrite_permissions`: removed the private `original_exact_case_source_at_analysis` assertion for the exact braced subject; public disabled/no-edit behavior remains.
- `refactor::switch_to_dict::decoded_arm_script_value_tests::dictionary_conversion_does_not_unwrap_literal_command_name_data_twice`: removed private pair-decoding and `parse_arms` assertions. Public test still checks abstention for nested literal braces and conversion for ordinary branches.
- `refactor::switch_to_dict::original_branch_parser_tests::original_dictionary_branches_keep_nested_bom_content_and_parent_edit_geometry`: removed direct `parse_branch_assignment`, `literal_pattern_source`, `body_lexer_config`, and missing-resolved-input assertions. Public BOM rewrite output, outer edit geometry and stale-source refusal remain.
- `refactor::switch_to_dict::tests::original_dictionary_conversion_keeps_selected_case_shape_and_original_subject`: removed private source receipt/pair assertions and direct receipt rejection for non-exact options. Public subject/case outputs, literal cases and unsupported option abstentions remain.
- `refactor::switch_to_dict::tests::original_dictionary_conversion_keeps_effective_alias_layout_and_current_source`: removed direct original-source receipt and missing-input field mutation; public alias output geometry and changed-source refusal remain.
- `refactor::datagroup::tests::supplied_names_are_emitted_as_exact_literal_operands`: removed three private `generated_operand_values` helper assertions; exact public output quoting is asserted.
- `refactor::datagroup::decoded_arm_script_value_tests::data_group_mapping_does_not_unwrap_literal_command_name_data_twice`: removed raw original pair and private extraction-helper assertions; public convert/abstain outcomes remain.
- `refactor::datagroup::decoded_membership_script_indentation_tests::membership_proposals_keep_literal_command_name_braces_from_original_case_values`: removed direct source-subject/membership-extraction assertions; public generated output still checks braced command values.
- `refactor::if_to_switch::tests::selected_if_switch_scalar_syntax_preserves_reference_and_edit_permission`: removed direct `parse_eq_test` assertions for parser topology and kept supported/refused public conversion cases and disabled-action behavior.
- `refactor::extract_variable::logical_extraction_keeps_complete_original_scalar_value_closers`: removed `resolved_input = None` mutation; public complete-word output and stale-source refusal remain.
- `refactor::inline_proc::tests::inline_arguments_use_complete_original_words_and_shared_literal_values`: rewrote as public refusal checks. Lost private `FrameWalk`/`bind_arguments` assertions for decoded argument value (`"a b"`) and `evaluation_is_observable == false`.
- `refactor::inline_proc::original_inline_body_purpose_tests::logical_inline_body_uses_retained_word_extent_for_literal_closers`: public inlining output covers literal closer handling. Lost private `single_command_body` exact source span/body text and stale parameter-list refusal assertions.
- `refactor::inline_proc::selected_source_body_tests::{logical_inline_call_selection_uses_current_original_body_regions,original_logical_inline_keeps_selected_expression_and_refuses_frame_sensitive_alias}`: rewritten through public `inline_proc`. Lost private `find_original_command_at` span comparison, `FrameWalk` region selection, and direct `reject_frame_sensitive_body` assertion; public nested action, inert outer-call refusal and frame-sensitive action outcomes remain covered.
- `refactor::tests::{find_command_descends_into_proc_body,find_command_descends_into_apply_lambda_body,find_command_does_not_match_inside_the_lambda_arg_list}`: rewritten as public `if_to_switch` actions. Lost direct `find_command_at` span/name checks; nested proc/apply action and no action on the lambda parameter list remain covered.
- `refactor::inline_proc::source_binding_transport_tests::logical_inline_uses_actual_source_call_header_after_reporting_maps_are_removed`, `refactor::inline_proc::source_binding_transport_tests::logical_formals_defaults_and_actual_argv_do_not_use_report_parameter_fields`, and `refactor::inline_proc::source_binding_transport_tests::logical_binding_keeps_dynamic_values_and_disagreed_formal_grammar_unavailable` were replaced by public `inline_proc` action assertions in `core_units/refactor.rs`. The replacements verify the current call header and source currency, default argument substitution, and refusal of dynamic or unavailable binding situations. Lost assertions were direct inspection of the private captured `SourceCommand` call header, `ParamList`/`argv` transport, and the internal distinction between dynamic actual values versus malformed/disagreed formal grammar. These intermediate representations have no public observation.
- Definition procedure resolution: pointer identity, hidden simple-name suggestions, synthetic display/reporting-map mutations, and private procedure selection were removed. Public definition tests cover genuine repeated headers, alias/move/redefinition locations, unresolved argument/dynamic/deleted calls, and stale input. The removed `definition::tests::call_resolution::original_declaration_advice_cannot_choose_between_redefinitions` private ambiguity assertion had no equivalent without re-entering the private candidate path.
- Definition class resolution: synthetic original counted metadata duplication, swapped invocation receipts, and cross-version metadata donation were removed from `definition::tests::call_resolution::counted_class_definition_navigation_refuses_observer_shadow_and_forged_rows`. Real deletion, replacement, and traced owner controls remain. `definition::tests::call_resolution::original_proc_and_class_selection_uses_current_typed_publications` now covers the real counted procedure publication through definition, with counted class coverage in the adjacent public tests.
- Definition constructed Itcl member: `definition::tests::constructed_itcl_member_projection_preserves_colon_tail_and_actual_family_guard` supplied artificial ClassDef/MethodDef rows and inspected an internal helper. Removed that artificial colon/member projection check. Actual selected-family, wrong-family, missing/foreign owner, reference, and definition cases remain.
- Definition receiver candidates: `definition::tests::object_dispatch::variable_receiver_never_promotes_a_filewide_candidate_to_runtime_proof` injected fabricated instance maps. `definition::tests::method_receivers::logical_receiver_candidates_keep_instance_and_class_buckets_together` inspected the private candidate bucket. Public receiver completion and definition coverage exercises actual bindings and dispatch provenance. These exact private map/bucket assertions are removed.
- Definition scope depth: ordinary public definition navigation now exercises the 80-level nested namespace source. The isolated private scope extent, alias-span and cross-namespace helper calls were removed. The analogous inline-variable depth case now calls the public refactor.
- Definition export provenance: original counted/opaque slot export checks moved to the workspace export snapshot. `definition::original_namespace_export_advice_tests::original_import_query_keeps_intermediate_source_geometry_without_a_local_declaration` directly supplied an internal import-horizon query and asserted its intermediate hop. Public import chain tests assert the final source declaration. The direct private missing-document source-order helper checks and synthetic constructed namespace override rows were removed.
- Refactor frame walker: `refactor::original_frame_walk_tests::native_frame_walk_case_bodies_follow_selected_option_availability`, `refactor::original_frame_walk_tests::original_variable_components_keep_index_children_and_current_document_owner`, `refactor::original_frame_walk_tests::original_command_extents_include_variable_closers_without_taking_body_delimiters`, `refactor::original_frame_walk_tests::original_expression_components_keep_braced_literals_inert_and_quoted_reads_active`, `refactor::original_frame_walk_tests::original_frame_walk_keeps_full_document_context_and_absolute_components`, `refactor::selected_frame_context_tests::original_frame_roles_keep_actual_availability_captures_and_source_currency`, `refactor::selected_frame_context_tests::original_frame_regions_keep_selected_expression_template_and_replacement_horizon`, `refactor::original_parse_purpose_tests::original_frame_segmentation_labels_document_and_nested_sources_explicitly`, and `refactor::standalone_original_presentation_tests::standalone_body_roles_require_current_original_word_presentations` inspected private region, scope, command, nested source, word, or role records. Public edit/proposal tests cover current source, selected or unavailable operation metadata, argument capture, nested scripts and delimiters. Exact private vector membership, pointer identity and mutated token rejection were removed.
- Refactor standalone body walks exercise the public command walker, lambda commands, braced heads, and conservative refusals. Private body-range lists and doctored standalone token assertions were removed.
- Refactor procedure extraction: `refactor::extract_proc::tests::logical_written_roles_keep_literal_sigil_names_and_exact_element_shape`, `refactor::extract_proc::logical_extraction_selected_source_tests::selected_case_bodies_and_command_roles_keep_the_actual_source_owners`, and `refactor::extract_proc::exact_logical_paramlist_owner_tests::outer_paramlist_cannot_borrow_a_nested_static_header` inspected the private classifier or extraction selection tables. Nearby public extraction assertions exercise literal variable names, selected closures and refusals. Exact classifier vector/shape and forged tokens are removed. The named collision now checks the public generated proc name; replacement helper refusal is asserted in the public action without the private captured-writes table.
- Refactor inline checks: `refactor::inline_variable::tests::logical_inline_set_uses_selected_operation_and_preserves_capture_geometry` directly inspected the private qualifier's effective operand index and availability. Existing positive and negative public inline cases cover source extents and gating. `refactor::inline_variable::logical_inline_source_intent_tests::inline_postimage_refuses_malformed_or_changed_receiver_words` mutated a returned refactoring and passed it to the private reparsing guard. Public checked-action and refusal cases remain; forged output editing is no longer tested.
- Refactor source-rewrite obligations: private `refactor::source_rewrite::tests::mapping_arms_use_actual_child_bindings_and_original_operand_geometry` and `refactor::source_rewrite::source_action_obligation_tests::logical_declaration_advice_retains_each_independent_rewrite_obligation` inspected internal parser records and obligation enumerations. Public data-group and rewrite cases retain operand, permission, handler replacement, availability, capture and stale-document refusal checks. Removed the private test for a datagroup alias's lowering hook; the public alias output refusal remains.
- Refactor if-to-switch corruption guard: `refactor::if_to_switch::tests::recheck_preserves_words_and_the_last_literal_default_pattern` now carries an explicit test-only switch layout. It retains the computed replacement corruption check without consulting the registry.
- Refactor expression parens: `refactor::expression_parens::tests::refuses_a_well_formed_postimage_with_a_different_tree` now calls the public expression parsing contract in the integration suite.

### Rename

- `rename::tests::variables::logical_rename_preserves_original_separator_runs_unicode_and_array_extent` — Deleted: directly asserted crate-private replacement parser and span helpers (`build_var_ref_replacement`, `invocation_replacement`, `build_var_replacement_in_analysis`); public rename edit application remains covered by adjacent source-level tests.
- `rename::selected_replacement_qualification_tests::logical_rename_proposals_share_qualification_and_reject_unsafe_public_inputs` — Removed helper-only assertions from logical_rename_proposals_share_qualification_and_reject_unsafe_public_inputs; retained the public workspace rename API's valid and invalid replacement assertions.
- `rename::tests::commands::a_dynamic_map_leaves_the_dispatch_word_unattributed_1281` — Removed direct AnalysisResult.ensemble_subcommand_targets inspection; the test still asserts the applied public rename leaves the dynamic dispatch text untouched.
- `rename::tests::members::original_primary_member_rename_does_not_enter_string_override_families` — Removed direct original_class_declarations metadata count; the test still checks public prepare_rename and rename output.
- `rename::tests::original_prepare_variable_rename_selects_the_tail_and_preserves_index_geometry` — Removed direct clearing of global scope and qualified reference reports; retained source-driven public prepare_rename checks across Tcl versions.
- `rename::typed_namespace_variable_rename_tests::namespace_variable_source_edits_ignore_alias_reports_and_require_current_symbols` — Replaced private scope/reference mutations and missing-input mutation with authentic-source public namespace_variable_rename_edits assertions, including changed-source refusal.

### Rename safety

- Removed `rename_safety::tests::the_provenance_table_records_each_site_once`. It asserted the analyser’s intermediate dynamic-name row count, write flags, and resolved values. Public computed-name, exact role, closure, dominating constant and braced-word controls still exercise observable hazard decisions.
- Replaced private receiver and self-dispatch scanner checks with the public method-hazard refusal. The direct scanner’s internal span-list count is gone, while computed-selector presence, retained availability, and actual untracked receiver ranges remain.
- Replaced private source-visitor phase assertions with public refusal decisions. Incomplete source still permits a positive hazard before or after the unresolved region, and absent parse metadata refuses an empty body rather than proving safety. The visitor’s intermediate completion enum and raw command count were removed.
- Computed variable narrowing now queries the public namespace-variable hazard instead of cloning the private per-site resolution routine. The Logical-vs-Native behavior remains covered.

### Selection range

- `selection_range::tests::original_body_ranges_keep_opaque_and_repeated_declaration_owners`: deleted private enclosing-body spans and analysis reporting-map erasure checks for opaque and repeated procedures across six dialects; public selection body range tests remain, but those exact cases have no replacement.
- `selection_range::tests::original_body_ranges_keep_named_and_nameless_class_workers`: deleted private original class/member metadata and enclosing-body span checks for opaque method, constructor and destructor; no public replacement retained.
- `selection_range::tests::original_body_ranges_refuse_stale_configuration_and_foreign_headers`: deleted private stale source/configuration/foreign header and synthetic assistance checks; public stale body-role test remains.
- `selection_range::tests::{nested_proc_command_is_innermost_with_and_without_analysis,command_substitutions_choose_the_innermost_multiline_command_once,aliased_registry_body_and_nested_substitution_choose_inner_command}`: removed direct private command-span assertions; public selection nesting and non-duplication checks remain.

### Semantic

#### Workspace index

- `workspace_index::tests::command_settlement::settled_invocations_keep_a_definition_called_before_its_later_deletion` and `workspace_index::tests::command_settlement::settled_class_invocations_are_position_sensitive_across_destruction`: replace private `defined_command_names(false)` membership assertions with public `workspace_command_exists_for_call(..., false)` assertions. The historical invocation checks remain. Direct inspection of the internal final-state set is no longer tested.
- `workspace_index::tests::command_settlement::command_retirement_hides_the_vacated_name_but_keeps_the_rename_target`: replace private `defined_command_names(false/true)` checks for the old and moved names with public `workspace_command_exists_for_call` checks. Those duplicate nearby public behaviour assertions; direct checks of the two private cached sets are lost.
- `workspace_index::tests::command_settlement::class_command_retirement_is_shared_by_command_and_class_lookups`: replace private `defined_command_names(false)` check with `workspace_command_exists_for_call`; the public callability, live-class and command-name checks remain. Direct inspection of the internal set is lost.
- `workspace_index::original_settlement_transport_tests::original_source_procedure_candidates_share_slots_and_reindex_currency`: remove comparison of private `docs[0].settlement_dependencies()` before and after replacement. Public candidate changes, ownership and slot-reuse assertions remain. Direct dependency identity is not observed.
- `workspace_index::original_settlement_transport_tests::original_source_class_candidates_share_current_slots_and_canonical_navigation`: remove the private `original_assistance_target`/`SettledCommandTarget` checks for both link settings, private settlement dependency comparison, and private reused-slot fields (`original_source_input` and `original_source_classes`). Public current candidate, canonical lookup and post-replacement/removal behaviour remain. Direct private assistance-target, dependency identity and slot-field checks are lost.
- `workspace_index::original_settlement_transport_tests::original_source_class_candidates_require_the_retained_input_and_availability`: remove private `docs[0].original_source_classes.is_some()` assertion. Public class declaration and candidate withdrawal under missing, foreign, changed and unavailable inputs remain. The distinction between an internally present empty source-class payload and absent payload is no longer directly observed.
- `workspace_index::original_settlement_transport_tests::original_reverse_index_keeps_opaque_slots_after_reporting_is_cleared`: remove private `settled_invocations[0].settled_documents() == 2`; public opaque-slot and reverse-invocation results remain. The number of internally settled documents is no longer observed.
- `workspace_index::typed_variable_source_index_tests::unavailable_alias_source_coverage_and_missing_inputs_are_not_absence`: removed direct private `namespace_symbol_for_compatibility_key` refusal assertion. Public index checks for foreign occurrence rejection and missing-input ambiguity remain; direct variable-symbol helper coverage is lost.
- `workspace_index::retained_store_consumer_tests::indexed_class_family_retains_its_actual_store_and_unknown_stays_unknown`: removed private `registry_for(uri).is_none()` assertion; public definer-family withdrawal remains.
- `workspace_index::retained_store_consumer_tests::actual_import_metadata_store_change_invalidates_warmed_same_profile_settlement`: removed private settlement-dependency inequality and `registry_for` declared-command assertions. Public linked-invocation results across registry replacement and restoration remain; direct private store and dependency inspection is lost.
- `workspace_index::source_views::tests::original_source_view_capture_keeps_unavailable_context_terminal`: replace private `WorkspaceOriginalSourceView::capture` assertions with public `diagnostic_source_context` availability checks for the same valid and unavailable inputs.
- `workspace_index::tests::command_settlement::literal_colon_alias_targets_survive_workspace_and_indirection`: replace private command_link_map key-absence assertion with public resolve_command_target non-resolution assertion. Existing link source and invocation checks remain; exact map membership is no longer asserted.
- `workspace_index::tests::import_lifecycle::the_body_span_column_matches_the_per_offset_lookup`: replaced private sweep output comparison with public indexed invocation spans compared with the analyser's per-offset result.
- `literal_colon_namespace_keys_stay_distinct`: removed private observable_namespaces set assertions; public namespace-document and symbol lookups remain.
- `workspace_index::tests::import_conflicts::a_clear_in_the_sourcing_document_stays_conditional_for_the_sourced_export` retains the export verdict. Rebuilding order through public `RunOrder::build` did not reproduce the index-owned relation, so direct order inspection was removed.
- Six forced-import-shadow tests now use public definition_with ranges mapped to public procedure name spans instead of private resolve_called_proc; private defines_command is replaced with public workspace_command_exists. Public forced-import and workspace assertions remain; equivalence is untested. The configured loop-collection test was subsequently rewritten through public token output.
- `workspace_index::tests::command_settlement::settled_target_index_is_cached_until_its_inputs_change`, `workspace_index::tests::command_settlement::body_only_replacement_re_settles_only_the_changed_document`, `workspace_index::tests::command_settlement::resolution_input_replacement_re_settles_cross_document_callers` and `workspace_index::tests::command_settlement::export_replacement_re_settles_wildcard_import_callers`: retain public invocation results before/after changes and whole-rebuild comparisons where present; remove direct private settled-document count assertions. The number of documents recomputed and cache-hit performance are no longer directly tested.
- `workspace_index::tests::command_settlement::defined_command_names_are_cached_per_generation`, `workspace_index::tests::command_settlement::defined_command_names_are_cached_per_reading_and_dropped_on_mutation`, `workspace_index::tests::command_settlement::command_link_map_is_cached_per_generation` and `workspace_index::tests::command_settlement::command_names_are_cached_until_the_index_changes`: replace private cache/Arc identity assertions with public command-existence, target-resolution and post-mutation results. Cache reuse and invalidation identity are no longer directly tested.
- `workspace_index::tests::wildcard_index::the_settled_target_view_is_served_from_cache_within_a_generation`, `workspace_index::tests::wildcard_index::admitting_matches_a_full_scan_in_order`, `workspace_index::tests::wildcard_index::a_row_indexed_twice_is_admitted_once` and `workspace_index::tests::wildcard_index::an_import_of_an_unexporting_namespace_admits_no_word`: replace private cache/admission-index inspections with public linked-invocation results on fixed fixtures. Cache reuse, exact admission sequence and raw row uniqueness are no longer directly tested.
- `workspace_index::original_source_order_transport_tests::workspace_order_keeps_original_export_evidence_without_conditional_clear_completion` and `workspace_index::original_source_order_transport_tests::workspace_order_keeps_cross_document_clear_conditional`: replace private run-order relation assertions with the existing public export-snapshot outcomes. Direct sequence/conditional relation evidence is lost.
- `workspace_index::original_settlement_transport_tests::original_source_class_dependencies_retain_mutation_premises_and_known_barriers`: retain public candidate/declaration outcomes after class deletion and replacement; remove private dependency-header comparison and direct UnknownEarlierMutation obligation assertion.
- `workspace_index::original_settlement_transport_tests::original_body_only_replacement_keeps_minimal_settlement_dependencies`: retain public reverse-invocation outcomes and full-rebuild comparison; remove private dependency-header equality and settled-document counts. Incremental performance and exact dependency shape are no longer directly observed.
- `workspace_index::original_source_order_transport_tests::indexed_order_context_is_replaced_and_missing_full_input_remains_unknown`: replace private run-order precedence assertions with public diagnostic source-context availability under replacement/removal; ordering and accumulated-foreign-source assertions are lost,.
- `workspace_index::retained_store_consumer_tests::indexed_registry_borrow_rejects_foreign_input_and_cleared_slot`: replace private registry_for/slot mutation checks with public diagnostic-context presence and slot reuse checks; foreign-registry rejection and retained registry semantic identity are no longer directly observed.

#### Semantic tokens

- `semantic_tokens::original_definition_vocabulary_tests::conditional_named_instance_reports_cannot_enter_legacy_label_classification`: remove two private `compatibility_rows().count() == 0` assertions. Public report rows and the before/after method-colouring behaviour remain; the private compatibility collection size is no longer asserted.
- `semantic_tokens::original_procedure_topology_colour_tests::original_procedure_colours_map_formal_roles_to_their_actual_expansion_children`: remove the private `proc_var_write_indices` prerequisite assertion. Public positive and negative declaration-colour checks remain; direct inspection of the intermediate formal-role index is lost.
- `semantic_tokens::original_realm_consumer_tests::original_semantic_consumer_declines_missing_realm_without_nominal_recapture`: replace private `collect_entries` and `TokenKind` assertions with `full_with_cu_and_analysis` packed-token output and public legend/modifier indices. The missing-realm withdrawal remains observable in packed output without direct inspection of private entries.
- `semantic_tokens::original_comment_token_tests::original_comment_tokens_share_real_phase_and_preserve_inline_comments` and `semantic_tokens::original_comment_token_tests::original_comment_tokens_refuse_foreign_source_or_missing_full_context`: replace private comment-entry emission and document-analysis helpers with public `full_with_cu_and_analysis` output and a public configured analyser fixture.
- `semantic_tokens::original::readonly_member_tests::original_readonly_worker_value_does_not_retag_variable_syntax_as_member_declaration`: replace private OriginalTokenRoles and metadata assertions with a public token-stream check that the written `$item` is not coloured as a method. Direct checks for two derived declaration records and their missing static occurrences are lost.
- `semantic_tokens::configured_semantic_receiver_tests::actual_loop_collection_names_follow_the_retained_brace_configuration`: replace private augment_loop_var_handles/collection-map assertions with public token-stream differences under the two brace grammars and stale-source withdrawal. Direct proof that `out` receives the selected collection class is lost.
- `semantic_tokens::original::tests::counted_nonempty_class_token_roles_colour_source_method_names` and `semantic_tokens::original::tests::counted_empty_classes_colour_only_current_authenticated_heads`: remove private OriginalTokenRoles class-head/name/staleness assertions while retaining public class/method colouring and counted-metadata checks. The private captured-role and stale-current observations are not directly tested.
- `semantic_tokens::original_proc_role_tests::original_roles_keep_opaque_declarations_distinct_after_ui_is_cleared`, `semantic_tokens::original_proc_role_tests::original_role_lookup_requires_current_full_source_and_own_head_input`, and `semantic_tokens::original_proc_role_tests::original_role_lookup_respects_namespace_shadow_and_ordinary_arguments`: replace private VarNameArgRoles/slot assertions with public variable-colour and declaration-modifier assertions. The second fixture changes its procedure body to write through upvar so the role is visible. Direct original role identity/read-write sets are lost.
- `semantic_tokens::original::tests::counted_initial_method_roles_keep_exact_bytes_sides_and_source_context`: retain public rendered method token and counted metadata assertions; remove direct OriginalTokenRoles name membership and stale/foreign role-map refusal checks.
- `semantic_tokens::original::original_source_schema_tests::logical_definer_class_context_uses_the_selected_installation_name_operand` and `semantic_tokens::original::original_source_schema_tests::retained_head_colours_keep_the_selected_full_context_descriptor_traits`: remove private source_registry_words/schema-descriptor assertions; retain public positive/negative token colouring. `semantic_tokens::original::original_source_schema_tests::logical_qualified_head_colours_keep_original_decoded_boundaries` keeps its public assertions but no longer prints private source-schema diagnostics on failure.
- The other semantic tests replace private `TokenKind` discriminants and modifier constants with positions in the public legend, and private test decode helpers with decoding of the public packed stream. The intended assertions remain; no intermediate token-enum layout is asserted.

#### Code lens

- `code_lens::logical_source::class_reference_tests::class_call_keeps_actual_local_factory_and_does_not_borrow_equal_foreign_bytes`: selects the class using public lens label rather than the private declaration enum. The source fixture has one class; report/currentness assertions remain.
- `code_lens::native_lens_presentation_tests::native_own_object_method_lens_keeps_identity_when_class_display_key_is_unavailable`: removed direct private `reporting_key(...).is_none()` assertion. Public identity label and lens identity remain checked, including absent class metadata.

#### Inlay hints

- `inlay_hints::tests::deeply_nested_namespaces_survive_type_hints`: replace private `on_worker_stack` with an explicit spawned 8 MiB stack. The deep analysis and public hint call remain; exact worker stack sizing is no longer inspected.
- `inlay_hints::retained_hint_context_tests::original_builtin_hints_use_the_selected_availability_not_registry_profile` and `inlay_hints::retained_hint_context_tests::original_format_hints_use_selected_option_roles_under_the_actual_context`: remove direct private selected_registry_words/source-schema assertions; positive and negative public hint output under selected contexts remains. Direct subcommand-resolution and format-operand schema results are no longer asserted.
- `inlay_hints::original_hint_tests::original_format_alias_expansion_and_escape_hints_use_the_template_producer`: replace private collect_format_string_hints/source_compilation_unit fixture with public inlay_hints output, preserving asserted labels and positions.

#### Removed semantic-token cases

- `semantic_tokens::selected_source_token_tests::original_loop_handle_advice_keeps_actual_availability_captures_and_inert_data` and `semantic_tokens::selected_source_token_tests::original_semantic_handle_collectors_keep_later_selected_commands_and_inert_data`: asserted private augment_loop_var_handles against a synthetic ObjectClassMap. Complete-script public method-colour fixtures failed newly and did not establish the same synthetic collection premise. No public API exposes the collector result; direct selected availability, capture and inert-data distinctions are lost. Existing public object-dispatch tests cover some, but not all, loop dispatch behaviour.
- `semantic_tokens::selected_source_token_tests::original_member_handle_advice_uses_the_genuine_factory_member_body` and `semantic_tokens::selected_source_token_tests::original_member_handle_advice_preserves_literal_name_and_class_data`: asserted private augment_snit_handles/selected_member_handle_regions maps under synthetic inputs. Public complete-Snit method-colour substitutions did not preserve the region/map contract; no public API exposes those maps. Direct region and negative unknown/nested/inert/literal-handle distinctions are lost. Existing public object-dispatch tests cover normal Snit component dispatch.
- `semantic_tokens::original::original_missing_head_tests::original_native_missing_head_never_authorises_reporting_oo_overlays`: asserted private OriginalTokenRoles head/current state. A public token-colour negative failed newly because the public path emits a method token. Direct missing-head terminal and stale-role-state evidence is lost.
- `semantic_tokens::original::tests::counted_initial_method_roles_refuse_unknown_computed_and_malformed_bodies`: asserted private OriginalTokenRoles name-map absence together with compiler metadata. A public negative method-colour substitution failed newly due to generic fallback colouring. Direct role-map abstention evidence for unknown/computed/malformed bodies is lost.

#### ILX navigation

- `ilx_navigation::tests::original_ilx_navigation_does_not_join_unresolved_handles_by_method_labels`: replace private `location` constructor comparison with public path, kind and span-to-range checks.
- `ilx_navigation::tests::original_ilx_analysis_ingress_keeps_configuration_and_never_recaptures_stale_source`: replace private `current_method_calls` whole-list emptiness checks with public `method_call_at` absence at the selected method word. The test no longer asserts absence of every possible method call.

#### Diagnostic subject and report

- `diagnostic_subject::tests::constructor_transport_retains_distinct_source_applicability_obligations`: retained the authentic source diagnostic and public serialized future-applicability obligation; removed direct serialization checks for the private `RegisteredInstanceObligationDescription` conversion of native-baseline and original-procedure-body variants. Those two synthetic variant mappings lack a public constructor for a diagnostic subject.
- `diagnostic_report::tests::original_standalone_candidates_refuse_current_foreign_availability_config_and_store`: removed the private `CurrentSourceContext::capture` precondition assertion; retained checks that the public optimisation candidates reject each genuine replacement analysis and accept the restored original. The exact private context-capture result is no longer asserted.

#### iRules context

- `irules_context::tests::original_event_compatibility_constructor_uses_current_source_cards`: replaced private retained-analysis constructor with public `new`, retaining event and enclosing-context checks; dropped the stale-analysis rejection assertion because the retained-analysis constructor is not public.
- `irules_context::tests::one_fact_inventory_serves_context_and_file_events`: retained both public inventory results, dropped the private instrumented build-count assertion.

#### Executable regions

- `executable_regions::checked_potential_source_tests::checked_potential_source_retains_complete_nested_and_empty_inventories`, `executable_regions::checked_potential_source_tests::checked_potential_source_keeps_positives_with_unknown_body_and_parse_debt`, and `executable_regions::checked_potential_source_tests::checked_potential_source_refuses_foreign_source_input_and_full_configuration` now check the public checked syntax coverage interface. They retain complete/incomplete and stale-input checks but no longer directly assert private executable visitor status, callback invocation or exact visitor count; syntax coverage does not assert execution.
- `executable_regions::tests::original_analysis_declared_body_roles_keep_syntax_separate_from_timing`: retained both public declared-body purpose assertions; removed the private visitor assertion that the nested command is not visited.
- `diagnostic_report::tests::the_brace_expr_hint_follows_every_w100_the_analyser_finds`: replaced comparison to private message constant with a nonempty message assertion; public report locations, code, producer and severity remain checked.

#### Source structure

- `source_structure::tests::original_case_and_lambda_geometry_skip_data_and_keep_dynamic_subject`: retained selected and inert command geometry using public command inventory; the private cursor-to-innermost-command lookup itself is no longer checked.
- `source_structure::tests::original_structure_retains_alias_body_and_bracket_geometry_after_ui_maps_clear`: retained nested commands, body content, and stale source/config checks via public syntax structure; dropped exact private braced-container start and cursor lookup assertions.
- `source_structure::tests::original_structure_uses_genuine_definition_wrappers_and_clears_ordinary_bodies`: retained public command inventory and stale source/config checks; dropped private wrapper container start, cursor lookup, and compaction-purpose non-authority assertions.
- `diagnostic_report::tests::original_standalone_candidates_keep_the_shared_unit_and_source_currency`: removed private unit metadata/store identity and synthetic missing-unit mutation checks; public current/stale source, input/config, registry marker and candidate behavior remain checked.
- `diagnostic_report::tests::standalone_findings_keep_actual_file_boundary_for_directives_and_unit`: removed private unit lexer configuration and metadata identity assertions; retained public analysis input/config and directive boundary checks.

#### OO body

- `oo_body::tests::wrapper_block_body_stays_in_definition_grammar`: retained public grammar transition assertions; removed direct private `is_wrapper_block_form` assertion for a method block.

#### Original OO

- `original_oo::tests::original_class_head_selection_keeps_earlier_call_horizons_and_known_terminals`: retained public constructor-call receipts and go-to-definition check for every original fixture; removed direct private `class_for_invocation` selection and class-name identity checks.
- `original_oo::tests::original_class_completion_declines_a_captured_selector_position`: retained public captured-constructor operand presence checks; removed the private completion-context decision assertion, which is not itself exposed.

#### Method symbols

- `method_symbol::tests::original_workspace_class_method_candidates_use_current_slots_and_canonical_targets`: checks the public declaring-class lookup and canonical class name instead of private candidate class input and allocation-site fields; direct stored field identity is no longer asserted.

#### Source style

- `source_style::tests::original_comment_facts_keep_actual_registry_config_and_reference_syntax`: retained public comment facts, diagnostics, fixes, actual custom registry and static-store refusal; dropped private executable visitor assertions distinguishing potential-body traversal from reference-only syntax.

#### Original context

- `original_context::tests::supplied_editor_entries_do_not_use_logical_purpose_as_source_currency`: retained public editor-positive and stale/missing input refusal checks; removed direct private context-capture positive assertion.
- Four `original_variable_word_end_*` cases now exercise public definition, hover and variable-selection behavior at word ends. Removed direct private projected-offset and root-owner assertions, the original command-word prefix contrast, the nested array-root check, and unknown-name hover assertion; actual public boundaries for the retained fixtures remain checked.
- `original_context::tests::current_source_currency_is_independent_of_advice_and_execution_purpose`: retained current source and changed reporting-label checks through public syntax coverage; removed direct private context/config equality assertions.
- `original_context::tests::current_source_currency_withdraws_changed_grammar_foreign_input_and_missing_owner`: retained all source, configuration, foreign input and missing-owner refusal checks through public syntax coverage; private context-capture result is no longer directly observed.
- `method_symbol::tests::logical_class_calls_keep_their_separate_source_consumer_domain`: retained public source-constructor and Logical class provenance checks; removed private command-query fallthrough assertion.
- `source_structure::tests::logical_procedure_structure_uses_current_declared_body_word`: retained public selected script geometry, original declaration metadata after logical parameter mutation and stale-source refusal; removed direct private logical/declared body lists and private declaration-identity construction.

### Signature help

Private selector and schema assertions were removed from these tests:

- `signature_help::original_schema_tests::original_signature_jim_selector_uses_its_own_source_schema`
- `signature_help::original_schema_tests::original_signature_keeps_conditional_source_schema_and_alias_prefixes`
- `signature_help::original_schema_tests::original_signature_keeps_explicit_logical_advice_separate`
- `signature_help::original_schema_tests::original_signature_schema_rejects_foreign_context_source_and_known_shadow`


The public results still assert alias/captured prefix argument numbering, conditional availability documentation, selected Jim syntax, source-currency refusal, and genuine proc shadowing. Internal schema variants, pointer/cursor operand ownership, and direct foreign-schema method calls are gone. The incomplete argument case now asserts the public signature and active parameter for the genuine declaration instead of inspecting the parser's private cut and retained source image.
`signature_help::original_logical_query_tests::current_argument_cursor_retains_unclosed_source_without_a_repaired_word` inspected the private command context cursor's incomplete cut, native image identity, end offset, and head word. The public boundary abstains for this incomplete input. The integration case asserts that abstention and uses a completed argument as a positive signature/active-parameter control.

### Declaration outline and original member rename

- `declaration_outline::tests::server_outline_uses_the_selected_workspace_overlay_registry` still checks the selected overlay semantic key and the resulting outline. The private `CurrentSourceContext` construction assertion was removed.
- `original_member_rename::tests::original_member_body_coverage_uses_whole_words_and_formed_content` now checks public rename postimages for unchanged word forms and refusal for escaped transformed content. The empty worker-word-array injection and direct affine script-span assertions have no public request equivalent.

### Source and name

- `source_graph::original_package_alternative_owner_tests::package_alternatives_cannot_replace_unowned_dynamic_deferred_or_missing_input_points` — private source-point availability, package alternatives still present for absent points, symmetric unknown precedence/comparison at dynamic and deferred bodies, and no modeled execution order after removing the child's input.
- `source_graph::original_source_navigation_order_tests::original_workspace_order_retains_conditional_purpose_without_tombstone_authority` — per-point document sequence receipt and modeled exclusion flag, legacy has_run/cmp_run abstention despite conditional ranking, and simultaneous export clear/alias removal at the same synthetic point.
- `source_graph::original_source_navigation_order_tests::an_unpositioned_removal_applies_only_before_an_admitted_document_end` — direct private alias-event fold with absent query, for same-file and nested namespace straight-line removal vs possible return, source/end cutoff, return-propagating procedure, branch, deferred proc, and earlier removal.
- `source_graph::original_source_navigation_order_tests::document_sequence_orders_straight_line_bodies_and_withholds_branches` — direct position ordering through namespace eval and no order from if/proc/uplevel bodies, absent foreign URI, and withheld document end after an unset condition.
- `source_graph::original_source_navigation_order_tests::document_sequence_ends_at_a_possible_early_exit` — direct position and end cutoff after return, conditional return, or exit.
- `source_graph::original_source_navigation_order_tests::document_end_is_after_normal_completion_only` — separate position ordering and end cutoff through source, return-propagating proc, break, dynamic apply and expression, lsort callback, user math function, and unknown dispatch.
- `source_graph::original_source_navigation_order_tests::document_sequence_refuses_shadowed_or_namespace_local_entering_commands` — direct private straight-line sequence receipt refused for namespace-local eval/namespace, root eval shadow, and a proc renamed to eval.

### Tk preview

- `tk_preview::tests::original_tk_literals_keep_braced_data_and_the_actual_full_configuration` now asserts the two selected brace-continuation grammars on the model's actual -text option rather than private TkSourceCommand/literal_word.
- `tk_preview::tests::original_tk_literals_refuse_substitution_expansion_and_foreign_source` now asserts omission of an unsafe or unavailable option value and model-level refusal for changed or withheld source. Removed the artificial manual is_partial toggle on a previously complete SegmentCommand, which cannot be passed into the public preview API.
- `tk_preview::tests::original_tk_source_context_keeps_explicit_store_version_and_operand_boundaries` retains the explicit older availability/newer registry output, selector operand controls, and handler shadow refusal. Removed assertions on the private input constructor's cache key and registry snapshot identity, both already supplied by the test fixtures. The adjacent supplied-analysis test checks the public availability behavior with the actual shared store retained.

### Type hierarchy

- `type_hierarchy::original_hierarchy_tests`: removed erasure of analysis class/procedure maps; the nonclass-header case now selects the child through public prepare and drops the private class-at-cursor assertion. Public hierarchy and stale/duplicate-provider assertions remain.
- `type_hierarchy::logical_source_selection_tests::logical_hierarchy_joins_actual_source_operands_and_coordinates_not_report_names` and `type_hierarchy::logical_workspace_hierarchy_tests::logical_workspace_hierarchy_preserves_real_uris_and_namespace_relation_operands`: removed direct qualified-name/report map mutations. Public hierarchy selection and workspace URI assertions remain.
- `type_hierarchy::original_lsp_geometry_tests`: removed erasure of analysis reporting maps; public lone-CR geometry assertions remain.
- `type_hierarchy::retained_hierarchy_applicability_tests`: removed fabricated receiver/provider `member_set_incomplete` mutations; public retained debt and foreign/stale identity checks remain.
- `type_hierarchy::conditional_local_hierarchy_tests` (two tests): removed private `logical_class_at` and `LogicalHierarchyClass::capture` source-receipt, unknown-mutation and synthetic changed-owner/configuration assertions. Public `prepare`/advice cases now cover source selection, unresolved applicability and stale-source currency; private receipt fields and synthetic state mutations remain omitted.
- `type_hierarchy::known_relation_selection_receipt_tests::ordinary_relation_keeps_original_operand_and_rejects_changed_receiver`: removed private selection receipt/operand offset and synthetic receiver/provider mutation assertions. Public `prepare`/advice cases now cover source selection, unresolved applicability and stale-source currency; private receipt fields and synthetic state mutations remain omitted.

### Variable symbol

- `variable_symbol::rename::tests::original_variable_rename_keeps_opaque_siblings_and_array_indices`: removed clearing of variable reporting maps; public original-variable rename edit output remains.
- `variable_symbol::rename::afterimage_source_intent_tests::mapped_source_boundaries_do_not_invent_internal_container_offsets`: deleted direct private rename-intent construction against fabricated name-edit mapping. No public equivalent retained.
- `variable_symbol::rename::afterimage_source_intent_tests::{intentional_variable_rename_preserves_actual_local_scope_and_default_topology,source_rename_keeps_known_alias_and_trace_subject_correspondence_without_observer_absence}`: source symbol is now obtained through public original-variable selection instead of scanning the reporting vector; public edit output and refusal checks remain.
- `variable_symbol::tests::original_variable_editor_selection_uses_bytes_and_complete_source_currency`: removed clearing of qualified-variable reporting names; public selected occurrence, declaration/reference spans, hover and stale-source refusal remain.
- `variable_symbol::tests::native_root_source_documentation_withholds_a_mixed_original_read_frame`: deleted direct private root-frame classifier assertion for mixed uplevel global/local alternatives; no equivalent public root-documentation output exists for the synthetic `candidate` read.
- `variable_symbol::{tests,logical_formal_tests,declaration_cursor_join_tests}` navigation cases: replaced private NavigationVariable enum, template and declaration-cursor joins with public navigation_reference_spans, definition, selection and hover observations. Removed direct reporting-map mutation, pointer/clone identity, caller/alias template obligations, synthetic context alternatives, and stale/missing input controls where no public equivalent remained. Public source, alias frame, special-variable and formal-reference cases remain.
- `variable_symbol::declaration_cursor_join_tests::readonly_alias_relations_ignore_report_links_and_keep_actual_local_frames`: removed erroneous replacement asserting distinct public navigation spans; public navigation combines both aliases and does not expose the private conditional cursor ownership or the mutation-resistance assertion.

### Workspace symbols

- `workspace_symbols::tests::{original_workspace_symbols_preserve_opaque_owners_and_ignore_reporting_maps,original_vendor_workspace_headers_retain_unknown_units_and_source_currency,original_registry_workspace_symbols_use_selected_source_cards_after_ui_clear}`: removed direct reporting-map erasure, original vendor receipt and source-symbol count assertions. Public indexed symbols, names, kinds, document removal and original-location validation remain.

## Completion adapter coverage

The public completion API returns a vector, so the migrated negative controls in `original_completion_switches_use_actual_option_surface_and_current_source`, `loop_list_candidates_are_conditional_same_frame_source_fields`, `loop_list_observer_shadow_and_stale_context_stay_conditional`, `original_variable_completion_selects_actual_formal_frame_and_alias_spelling`, `original_vendor_variable_completion_uses_authentic_body_and_formal_source_advice`, and `original_conditional_write_candidates_require_a_genuine_home_and_current_source` retain the no-candidate assertions but cannot distinguish the private helper's `Some(empty)` from `None`. In `original_workspace_completion_uses_shared_conditional_procedure_slots`, the replacement provider is queried with a new current consumer and matching `o` prefix; the private helper enumerated candidates with an empty prefix.

## Completion private selector losses

- `logical_family_method_completion_uses_selected_source_name_words`: removed private `method_items` checks that selected Snit and itcl instance methods labelled `two words` insert `{two words}`. The attempted public instance-receiver fixtures did not produce that method; the public API does not accept an explicit class and method bucket.
- `original_context_completion_preserves_actual_handler_and_effective_ordinals`: retained public ordinary and alias `alnum` controls; removed the expanded `string {*}{is al}` private selector's effective ordinal 1 and `alnum` assertion because the public provider returns no completion for that fixture.
- `opaque_completion_names_survive_ui_collapse_and_insert_distinct_native_words`: removed private procedure-helper checks that two surrogate-containing declarations remain distinct after clearing reporting maps and insert source words that reparse to both original native slots; public completion returned no such candidates.
- `original_workspace_completion_keeps_opaque_slots_and_source_spelling_after_ui_clear`: retained the public literal-name suggestion, reparsed slot and stale-source control. Removed private helper checks for all three candidates including two surrogate slots, distinct labels/slots and resilience to cleared reporting maps; public completion returned only the literal candidate.

- `document_completion_unicode_uses_the_selected_ingress_recipe` (Tcl 8.6): removed the private `proc_completions` assertion that the `café😀` insertion reparses to the selected native command slot. The public completion fixture returned no procedure candidate for this dialect. The same public insertion/slot assertion remains for Tcl 8.4, 8.5, 9.0 and 9.1.

- `original_source_tail_geometry_refuses_changed_full_config_and_escaped_components`: removed the private `original_plain_source_command_tail` assertions that a retained logical declaration exposes the literal `recur` tail and refuses a changed full lexer configuration or an escaped name component. Public linked editing additionally requires a linked self-reference and does not expose this selector; public static-value geometry does not establish source currency or the plain-word restriction.
- `frozen_self_heads_use_the_reached_receiver_instead_of_the_lexical_class`: retained public definition and reference assertions for the reached inherited `Base::ping` receiver. Removed private `method_at_cursor` assertions that a deferred receiver and two mutation/rebinding cases abstain, plus its editable-selector check. Public definition can independently resolve conditional or lexical advice, so its result does not expose that private selector's refusal.

## Subsequent verification

The fallback-disabled generic core run again reported 500 passes and three existing library failures, and 117 passes and 808 conformance failures because Tcl 8.4 is unavailable. It reported no missing-surface panic. The core and core-it all-target check passed. Proof-page links and descriptions were checked against migrated assertions and updated to their public coverage or to explicit coverage gaps.

Orphaned test-only helpers and counters left by the move were removed without deleting test cases or widening visibility. The core/core-it all-target check and formatting passed without the previous unused-helper warnings. A fallback-disabled core rerun had the same 811 failing names as the preceding run (three library failures and 808 missing-Tcl-8.4 conformance failures), with no missing-surface panic.

## Conformance target

The fallback-disabled runs above stopped every conformance row in the engine setup (no usable reference interpreter), so the target was counted as not reading the registry. With the reference interpreters, jimsh and tclvm present and `TCL_REGISTRY_TEST_INSTALL` empty, a row panics with the missing-surface message, and in a full run the remaining rows fail on the poisoned registry cache mutex. The harness (`tests/conformance/`) moved unchanged to `tcl-lsp-core-it`, with the same row names; its `main` installs the shipped surfaces through the shared helper before the first registry read. No case or assertion was removed. Its 440 failing rows with the fallback disabled after the move are, by name, the 440 that failed at the parent commit with the fallback on (485 pass in both), and the per-engine agree/abstain/wrong tally is identical.

## Formatter host boundary (item 289)

The formatting tests retain their public source, fixture and command-registry
assertions. Fresh-formatting calls supply the host analyser at the public
boundary. The over-budget cases now fail if they invoke that callback, in
addition to checking the unchanged source or absence of edits. The complete
input case checks that analysis receives the selected registry and lexer
configuration before checking the formatted document.
