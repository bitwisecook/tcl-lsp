# Test partition: remaining owner questions

Prepared against `4514dc490` on 2 December 2026. These are decisions rather than fixture, baseline or export checks. The [earlier answers](decisions.md) already settle compiled environments, `ConstOps`, private assertions, cross-owner principles and small package exceptions; this file does not reopen them. The registry survey is a pre-P1 snapshot: see [P1 reconciliation](registry-p1-reconciliation.md).

## 1. Whole-registry closed-evidence audit

`commands::closed_evidence::tests::no_closed_row_overrides_an_authored_fact` checks the complete relationship between closed rows and authored descriptors. The rows will belong to separate surface crates, while the core cannot depend on those crates. Where should the *whole assembled set* orphan/override audit live after extraction?

Suggested answer: keep owner-local checks with each surface and put the cross-surface assembled-set contract in `tcl-catalogue` integration tests, using a public validation result if the production install path has one. If no such observation exists, decide whether a source/xtask gate is the intended whole-set check rather than widening visibility solely for the test. This preserves both local and whole-set coverage without a core-to-surface edge.

## 2. Legacy comparison and source-shape invariants

Several registry tests compare the new model with private old-model or uncached implementations; examples include `model::assembly::per_spec_visibility_matches_the_old_model_for_every_profile` and `registry::tests::native_registration::native_registration_cache_preserves_every_dialect_and_frozen_generation`. Other tests, such as `relation::tests::no_registry_table_declares_a_bare_relation_slice` and `security_floor::tests::every_security_bearing_field_is_in_the_floor`, enforce source/table shape rather than a public result.

After the migration, should the old implementations and these shape checks remain as internal acceptance gates, or should they be retired under item 499 once equivalent public behaviour or a source gate is named? Suggested answer: apply decision 4 separately to each invariant; retain an owner-local private check only when it is still a necessary production invariant and has no suitable public equivalent, and record the chosen replacement or reason for retirement. Please identify any legacy comparison you require to remain permanently.

## 3. Native dictionary policy boundary

Three item 117a rows combine registry-selected `NativeDictionaryDialect` behaviour with the returned runtime root/path schedules: `dictionary_variable_ordinal_matches_current_native_key_values`, `original_path_publication_keeps_jim_worker_separate_from_c_lookup_frontier`, and `original_jim_root_schedules_keep_path_array_and_required_unset_purposes_separate`. The model must not acquire a reverse dependency on registry.

Should the runtime policy be exposed as a production API owned by `tcl-native-model`, with selector checks retained in registry, or should these assertions remain together at the registry/integration boundary? Suggested answer: split only where the actual production API already has a model-owned policy contract; otherwise retain the combined public contract at its registry owner until a production-driven interface is designed. Do not introduce a test-only interface or dependency.

## 4. Combined diagnostic output

Some tests collect the union of `Analyser::analyse` and `CompilationUnit::run_all_checks` output and cannot establish which producer emitted a particular code. Examples include the P151 `fp_bnd_06_*` W233 tests and P145 `fp_ds_01_genuine_dead_store_still_fires`. The observable result is a public diagnostic, but its semantic facts and producer paths can span crates.

May these remain end-to-end `tcl-diagnostics-it` contracts for the combined public output, provided producer-specific coverage stays with its owner, or must they stay held until each assertion is attributable to one producer? Suggested answer: permit the combined integration contract when the union is the intended public behaviour; do not count it as proof of a particular producer or move the upstream fact tests with it. Confirm that public `CodeFix` payload and span assertions, such as `analyse_w308_1330_quick_fix_span_matches_the_diagnostic`, are part of that diagnostic contract.

## Not questions requiring an owner answer

The model, values and IR reviews found no new owner decision outside recorded 264a overlap alternatives. Their remaining fixture rewrites, installer removal, public paths, historical identity and split-build checks are verification work. P1's removal of the old debug fallback and movement of the install-contract tests are source reconciliation work, not a new decision about fallback ownership. Historical baseline failures still need investigation; they are not assumed to be regressions or passes.
