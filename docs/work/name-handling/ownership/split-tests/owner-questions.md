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

## Owner answers (2 December 2026)

Answered against `c4325a354`. Each answer was checked against the source it names at that commit; the facts relied on are given with it. None of these answers approves a move on its own: each still goes through item 499 with its reason recorded.

### 1. Whole-registry closed-evidence audit

**Answer: make the invariant production behaviour, partitioned by group, and observe the whole set through the install path.**

Facts: `closed_evidence::apply(group, specs)` (`tcl-registry/src/commands/closed_evidence.rs:127`) is called by the `tcl` and `tcllib` collectors only, and `CLOSED` is already keyed by group and generated by `scripts/dev/gen_closed_evidence.py`. `install()` returns only `InstallConflict` (a different surface list); there is no public validation result today, and the test reads pre-`apply` authored specs, which nothing public exposes.

1. The two properties the test checks, *no orphan row* and *no override of an authored fact*, are production invariants: a closed row that contradicts its authored facts, or names no shipped row, is wrong data that `apply` would otherwise silently merge. `apply` enforces both for its own group and fails collection with a message naming the row. This is a behaviour change, not a visibility change.
2. The generator emits one table per group, and each table moves with its surface crate beside that surface's collector. The core keeps `apply`, `closed_domains` and the descriptor types; it gains no edge to a surface.
3. The whole assembled set is then covered by a `tcl-catalogue` integration test (beside `tests/install_contract.rs`) that installs `SHIPPED` and reads every spec. Installation runs every collector, so any orphan or override fails there, through the public path. No separate cross-surface orphan check is needed: with the table partitioned, a row cannot belong to a surface other than the one that applies it.
4. `no_closed_row_overrides_an_authored_fact` is deleted when step 1 lands, recorded under 499 as replaced by the production check and the install test. `command_evidence::complete_rows_match_the_c_evidence` is unaffected and stays with the evidence.

An xtask source gate is not the intended whole-set check; use it only if step 1 is rejected.

### 2. Legacy comparison and source-shape invariants

**Answer: apply decision 4 per invariant, as below. No legacy comparison is required permanently.**

- `model::assembly::per_spec_visibility_matches_the_old_model_for_every_profile`: **retire.** The old model is no longer production code; `old_available_after_p3` (`model/assembly.rs:979`) is a frozen test-side reconstruction. It was the migration's acceptance gate and that migration is done. Before deleting it, confirm that the behaviours it guarded which were deliberately changed (the Tk open-world rule) or are easy to regress (operator exclusion, the package gate) each have a direct public test through environment resolution; `tk_needs_an_open_world_or_an_explicit_require` is one. Add any that are missing to `tcl-registry-it`, then delete the comparison and the reconstruction together under 499.
- `registry::tests::native_registration::native_registration_cache_preserves_every_dialect_and_frozen_generation`: **keep the invariant, owner-local.** The cache and the `_uncached` paths are both production code (`registry/native_registration.rs:135,724` call the uncached path to fill the cache), and cache transparency plus invalidation of a frozen generation is a necessary production invariant with no public observation that can tell a stale cache from a correct one. It stays a `#[cfg(test)]` unit test in `tcl-registry` beside the cache. The same applies to `prerequisite_index_tests.rs`, which makes the same comparison. Do not widen `_uncached` beyond `pub(super)`.
- `relation::tests::no_registry_table_declares_a_bare_relation_slice`: **move to an xtask source gate.** It is purely source text, and its sources (`profiles.rs`, `events.rs`, `spec.rs`, `forms.rs`) will not all stay in one crate after extraction. The gate reads the same files at their new paths and keeps the `EventRequires` allowance. Delete the unit test when the gate lands, recorded under 499.
- `security_floor::tests::every_security_bearing_field_is_in_the_floor`: **keep permanently, owner-local.** It guards I6, `CommandSpec` and the floor both stay in the registry core, and it crosses no crate boundary. This is the one shape check required to remain. If `CommandSpec` ever leaves `spec.rs`, the check moves with it or becomes an xtask gate. It does not lapse.

For any other legacy or shape check found later, use the same order: a public test if one can observe it; otherwise an owner-local check if it is a production invariant; otherwise an xtask gate if it is source shape; otherwise delete it with the reason recorded.

### 3. Native dictionary policy boundary

**Answer: keep these three together at the registry owner. Do not move the policy into `tcl-native-model`.**

Facts: `NativeDictionaryDialect` is a trait defined in `tcl-registry/src/native_dictionary.rs:127` and implemented for `tcl_native_model::InvocationDialect`. Its policy types (`NativeDictionaryPathPublication`, `NativeDictionaryRootProtocol` and the related types) are registry-owned and consumed by `tcl-vm` and `tcl-compiler`. The model has no dictionary policy contract today, so there is nothing model-owned to split against, and creating one would only serve the test.

- The three tests move to `tcl-registry-it` as public-API tests of `NativeDictionaryDialect` over `InvocationDialect`, with the `observations.tsv` fixture going with them.
- Replace the private helpers: use `crate::model::resolve_environment` through the public environment resolution, and `crate::native_test_provider::profile("jim")` through the public profile path. `InvocationDialect::core_point` is already a `pub` field (`invocation_dialect.rs:115`), so the *authored-only* premise in `original_path_publication_keeps_jim_worker_separate_from_c_lookup_frontier` can stay as written.
- If a future production need gives the model its own dictionary policy, split these tests then, model assertions to the model and selector assertions to the registry. That is a design change of its own, not part of the test move.

### 4. Combined diagnostic output

**Answer: yes, they may be end-to-end `tcl-diagnostics-it` contracts for the combined public output.**

- The union of `Analyser::analyse` and `CompilationUnit::run_all_checks` is what a user sees, so it is legitimate public behaviour to pin. A combined test counts as evidence of that output only, never as evidence for a particular producer, and the upstream fact tests do not move with it.
- Presence assertions, such as `fp_ds_01_genuine_dead_store_still_fires`, need the owning producer to keep its own test showing that it emits the code. If that test is missing, file it before the move. Otherwise a regression in one producer could be hidden by the other.
- Absence assertions, such as the `fp_bnd_06_*` W233 false-positive tests, are stronger over the union and need no producer attribution.
- **Confirmed:** public `CodeFix` payloads and spans, such as `analyse_w308_1330_quick_fix_span_matches_the_diagnostic`, are part of the diagnostic contract and belong in the same combined tests. A fix's span and replacement text are user-visible.
- `tcl-diagnostics-it` does not exist yet. Until it does, these tests stay where they are (`tcl-compiler-it`) and are counted as held, not as moved.
