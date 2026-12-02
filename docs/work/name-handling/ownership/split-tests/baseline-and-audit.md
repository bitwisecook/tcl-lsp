# Crate split test survey — baseline and audit evidence

The draft classification counts below are a historical snapshot; use the
current TSV files and README for updated counts.

These tables are a source inventory, not an approved mechanical move list. They
need individual subject and public-boundary review, fallback-on and fallback-off
runs for every target, isolated reruns for poisoned registry-cache failures,
work-package assignments, and reconciliation against the paused 264a ledger.
Unknowns and historical baseline flags must not be treated as passing results.
No test or production source has been changed by this survey.

The 264a compiler, codegen and VM packages are paused; overlap rows require
both destinations to remain visible until the owner resolves ordering. The LSP
crates are owned by another session.

## Pre-push gate at the surveyed base

`make prep-pr` was run in a detached worktree at
`84e054b9df117b05cbd4a51e5ac27caa41342f16`, with a separate Cargo target.
The smoke manifest check failed on ten missing LSP test source paths and a
`tcl-lsp-server-it` smoke target without a manifest row. The complete output is
in `/tmp/prep-pr-work-retry3.log`; the failure lines were checked with
`grep -nE '(^error:|^Error:|^ERROR|missing smoke source|^make.*Error|no smoke-targets.tsv row|No space left|FAILED)'`.
The gate also ran formatting and generation in that disposable worktree; its
changes were not copied into the survey tree. A subsequent `git fetch origin
work` found the remote at the same base. The user explicitly authorised bypassing this gate for the non-release branch.

## Scope discovery

Plan items 251, 281 and 248 (`tcl-source`, `tcl-names`) are completed. Other
scheduled boundaries include 253 `tcl-binding`, 254 `tcl-lowering`, 255
`tcl-analysis`, 256 `tcl-native-plan`, 257 `tcl-diagnostics`, 284
`tcl-optimiser`, 258 `tcl-unit`, 286 `tcl-db`, 292 `tcl-compile`, and 293
`tcl-kcs-help` and `f5-explain`; 117a `tcl-native-model` is in progress.
Item 286 renames the explicitly excluded `tcl-lsp-db`, so its tests are
outside this survey. The additional candidate tables are an incomplete source-only census of seven
compiler boundaries, not partitions. In particular they omit integration and
macro-generated tests and the other named extractions. The requested
`build_atlas.py` was absent from the checkout.

## Lowering overlap census check

A source-path and test-leaf join compared the static candidate census with the
item 254 ledger. All 864 candidates in the step's retained source modules
matched unique ledger keys; all 912 candidates tagged P08, P10 or P11 also
matched and recorded the paused compiler integration alternative. These are
separate checks over overlapping sets, not additive totals. The census omits
generated and external integration tests. Apparent missing target strings
included abbreviated `P08 compiler-it` references and tests whose supported
split candidate belongs to binding, unit or syntax. A source review of the
flagged SSA cases did not establish a separate lowering harness. No target
was selected for a paused overlap.

## Dialect-threading integration baseline

The four item 254 integration candidates were surveyed with
`CARGO_INCREMENTAL=0` and separate `TCL_REGISTRY_TEST_INSTALL=1` and empty
settings, using `python3 scripts/dev/failset.py run -- -p tcl-compiler-it
--test it_2 dialect_threading:: -- --test-threads=1` for fallback on and the
same command with `--test-threads=2` for fallback off. The different argument
avoids the failset cache's environment-blind key. Each run reported 12 passed
and four failed among 16 tests. Both modes passed
`lowering_leaves_a_word_operator_raw_in_plain_tcl` and
`n5_else_across_a_blank_line_stays_standalone_under_the_f5_grammar`, and failed
`lowering_parses_a_word_operator_condition_under_the_irules_dialect` and
`n5_else_line_lowers_into_the_if_under_the_f5_grammar`. The first failure was
rerun alone with fallback on and the second alone with fallback off; both still
failed on their `If`-lowering assertions. The other failures were
`build_for_dialect_folds_a_word_operator_branch` and
`build_for_profile_folds_a_word_operator_branch`. These are possible baseline
bugs or stale expectations, not diagnosed causes. Full logs are
`/tmp/tcl-split-dialect-failset-on-full.log` and
`/tmp/tcl-split-dialect-failset-off-full.log`; isolated reruns are
`/tmp/tcl-split-dialect-isolated-on.log` and
`/tmp/tcl-split-dialect-isolated-off.log`. The separate Cargo target was removed.

## CFG integration survey

At `67e415f0032f0cb8749ac74dc859ce1ed44471ee`, the CFG suite was rerun
with `CARGO_INCREMENTAL=0` and an isolated target directory. Fallback on
(`TCL_REGISTRY_TEST_INSTALL=1`) used `python3 scripts/dev/failset.py run -- -p
tcl-compiler-it --test it_4 'cfg::' -- --test-threads=1`; fallback off used
`TCL_REGISTRY_TEST_INSTALL=` and the same command with `--test-threads=2`,
avoiding failset's environment-blind cache key. Each run reported 18 passing
and the same five failures named below. The failures were assertions, not
`NOT_INSTALLED` or poisoned-mutex panics. Logs are
`/tmp/tcl-split-cfg-resume-{on,off}.log`.

The `span_char_boundaries::` filter in the same integration binary was also
run in both modes with the same thread-count distinction. Each run reported
11 passing and three assertion failures: `a_compound_body_lowers_at_the_offsets_it_is_written_at`,
`a_substituted_try_finally_or_handler_body_is_not_lowered_at_its_written_offsets`,
and `the_zero_width_irule_still_reports_its_security_finding` (the latter is
outside the seven lowering candidates). These are possible bugs or stale
expectations. Logs are `/tmp/tcl-split-span-resume-{on,off}.log`.

An earlier targeted fallback-on run of `python3 scripts/dev/failset.py run -- -p
tcl-compiler-it --test it_4 'cfg::' -- --test-threads=1`, with
`CARGO_INCREMENTAL=0`, reported 18 passed and 5 failed. The failed names are
`cfg::a_flattened_catch_body_ends_a_block_at_each_statement`,
`cfg::a_try_handler_walk_reads_timing_not_keywords`,
`cfg::an_opaque_catch_keeps_no_words_beside_a_marker`,
`cfg::for_rotation_requires_a_non_stale_constant_init`, and
`cfg::switch_subject_a_release_may_read_as_an_option_stays_opaque`.
Full output is in `/tmp/tcl-split-cfg-failset-on-full.log`. Fallback off and
the span-target runs were not performed before the pause. The earlier isolated
Cargo target was removed.

## Compiler integration binary it_4 baseline

Using the Rust sources at `67e415f0032f0cb8749ac74dc859ce1ed44471ee`
(unchanged by the subsequent survey documentation commits), the complete
`it_4` test list contained 2,183 names. With `CARGO_INCREMENTAL=0`, an isolated
`CARGO_TARGET_DIR`, and `TCL_REGISTRY_TEST_INSTALL=1`,
`python3 scripts/dev/failset.py run -- -p tcl-compiler-it --test it_4 --
--test-threads=4 --skip deeply_nested_collection_loops_do_not_blow_the_static_walk_stack`
reported 1,787 passes, 395 failures and one filtered test. The fallback-off
run set `TCL_REGISTRY_TEST_INSTALL=` and used `--test-threads=3` to avoid
failset's environment-blind cache key; it reported the same totals and the
same 395 failing names. The named outcomes for all 2,183 tests are in
[compiler-it4-baseline.tsv](compiler-it4-baseline.tsv). Suite failures have
not all been rerun individually, so their causes remain unestablished and a
poisoned shared state may obscure them. The integration harness installs
surfaces itself in some cases; equal failsets alone do not prove that tests do
not read the registry.

Fifty failing P03 identities matched to the diagnostics ledger were rerun as
fresh exact-test processes in each registry-install mode. All 100 isolated
runs failed with assertion or panic output; none contained a missing-surface
or poisoned-mutex marker. Their names and assertion details are in
[compiler-it4-p03-diagnostics-isolated.tsv](compiler-it4-p03-diagnostics-isolated.tsv).
Inter-test ordering is therefore not necessary for these failures; their
semantic causes and any intra-test cache effects remain unestablished.

Eleven failing P07 identities matched to the unit ledger were likewise run
individually in both install modes. All 22 runs failed with assertion or panic
output, with no missing-install or poisoned-mutex marker. The first run used
`cargo test -p tcl-compiler-it --test it_4 <exact-name> -- --exact --nocapture`;
the remaining runs used the resulting `it_4` binary with the same exact-name
arguments, `CARGO_INCREMENTAL=0`, and explicit install mode. Names, panic
locations and assertion details are recorded in
[compiler-it4-p07-unit-isolated.tsv](compiler-it4-p07-unit-isolated.tsv).
These are possible baseline bugs or stale expectations, not diagnoses.

An initial serial fallback-on run was stopped while the excluded analyser
depth-stress test had been running for several minutes; it did not reach a
summary. Full failset summaries are in `/tmp/tcl-split-it4-skip-{on,off}.log`.
Some tests reported skipping reference Tcl interpreter comparisons because
the required Tcl versions were unavailable, so their pass flags do not
establish oracle coverage.

## Registry baseline

At commit `84e054b9df117b05cbd4a51e5ac27caa41342f16`,
`CARGO_INCREMENTAL=0 TCL_REGISTRY_TEST_INSTALL=1 python3 scripts/dev/failset.py run -- -p tcl-registry --lib`
reported 1,978 passing and eight failing tests. With
`TCL_REGISTRY_TEST_INSTALL=` it reported 1,111 passing and 875 failing;
the poisoned-cache failures were rerun individually as described below.
The eight fallback-on failures were:

- `commands::tcl::string_::tests::string_value_folds_match_tcl` — fallback-on log records an explicit NUL trim-set case: `["\0hi\0", "\0"]` returned `None`, while the test expected `Some("hi")`. The current fold explicitly declines subjects or trim sets containing NUL, explaining the mismatch. Direct probes with pinned Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0 and Jim 0.84-15-g2f8e155 all returned exactly `hi` for the explicit NUL trim set. A decline is conservative, so reconcile the test and fold eligibility rather than infer wrong runtime execution. The Rust test was not rerun.
- `normal_source_case::tests::normal_case_source_layout_keeps_native_compiler_decline_and_error_residuals`
- `registry::tests::argument_roles::format_and_pattern_arguments::source_aware_pattern_layouts_accept_proven_options_and_terminators` — fallback-on log records `FilesystemGlob` where the `glob --` case expected `Glob`; the command descriptor declares `FilesystemGlob`, and the pattern API documents that kind for filesystem paths. The expectation appears stale; the Rust test was not rerun.
- `registry::tests::argument_roles::role_capabilities::clause_grammar_roles_are_declared_capabilities`
- `registry::tests::invocation_resolution::resolve_invocation_exposes_subcommand_effects_through_one_semantic_view`
- `resolved_invocation::tests::argument_roles::original_logical_case_role_projection_keeps_selected_options_and_body_residuals`
- `resolved_invocation::tests::case_clauses::source_case_clause_projection_keeps_counted_bytes_and_unknown_option_selection`
- `resolved_invocation::tests::source_operands::authored_source_patterns_keep_payload_unknown_and_refuse_uncertain_layout`


The historical fallback-on registry log also records these unresolved
assertions; the Rust tests were not rerun for this source inspection:

- Three `case` projection tests expect `selection_unknown` for a dynamic
  subject with a known clause list. The current helper returns false when the
  option scan and subject position are known. The current public `CaseBodyOperands::selection_unknown` documentation defines
  the flag in terms of layout ambiguity from leading options. It specifies
  a separate continuation for unknown selection/error. Treat the old flag
  expectation as suspect and preserve coverage of the separate continuation.
- `clause_grammar_roles_are_declared_capabilities` reports Jim `loop` Body
  as undeclared. Its clause grammar assigns Body, while the checked static
  roles contain VarWrite; whether the declaration or capability check should
  account for the grammar is unresolved.
- `resolve_invocation_exposes_subcommand_effects_through_one_semantic_view` expects a read
  effect for `HTTP::header insert`; its authored lower-bound setter declares
  writes but not reads. The iRules contract needs checking before deciding
  whether the assertion or metadata is wrong.
- `authored_source_patterns_keep_payload_unknown_and_refuse_uncertain_layout` expects `Glob` for
  two filesystem glob operands and receives `FilesystemGlob`, consistent with
  the separate descriptor mismatch recorded above.

These failures are possible bugs or stale expectations, not diagnoses. The
remaining registry target and doctest results are recorded below.

## Earlier draft inventory snapshot

The counts and package sketches in this section record an earlier survey
snapshot. They have since changed; the [survey README](README.md) and
per-test inventories carry the current counts and open decisions.

- Registry 264: 1,986 library tests and 362 source-declared integration tests
  inventoried. All requested targets and doctests have been surveyed, but
  per-test dispositions and packages remain under review: 1,396 a, 338 b,
  129 candidate b, 1 c, and 490 unclassified or unknown.
- Values 280: 186 candidates across evaluator units, existing integration
  tests and other design modules; 178 are provisionally `a` and eight `b`.
  The proposed non-overlap package has 75 value tests across the unit and
  `tcl-values-it` targets (two lattice units and 73 unchanged integration
  bodies, all of which install shipped surfaces), below the requested 400–900;
  100 P12 module
  overlaps retain both candidates, and 11 client tests stay with their owners.
- Model 249/275–277: 254 source candidates, 51 located in integration
  harnesses, and two historical names unlocated. Current-source dispositions are 109 provisional `a`, 118 candidate `b`,
  and 27 unresolved; public rewrite equivalence and registry-read evidence
  remain open for many rows. Outside paused overlaps and other owners,
  11 are model unit-test candidates, two belong to values, and two diagnostic
  producer tests remain unresolved. The proposed `tcl-model-it` harness has no
  established eligible test yet; the package is below the 400–900 target.
- IR 252: 85 provisional candidates: 67 `a`, 13 `b` and 5 unresolved. Their
  P11 overlaps and the definition-script baseline conflict remain open.
- Additional draft inventories cover parts of binding, lowering, analysis,
  diagnostics, optimiser, unit, native planning, compiler orchestration, KCS
  help and F5 explain. They are not complete partitions.

No 400–900-test work packages have been approved. Decide the handling of tests
that span model, binding, unit, or BPF adapters without creating an upward
edge or widening visibility. The design and per-test bodies must determine
whether each public observation preserves its assertion. Historical 264a
baselines are not substitutes for this checkout's baseline.

The focused compiler command `CARGO_INCREMENTAL=0 TCL_REGISTRY_TEST_INSTALL=1
python3 scripts/dev/failset.py run -- -p tcl-compiler --lib cfg::tests::`
reported 22 passing tests; the same command with `TCL_REGISTRY_TEST_INSTALL=`
reported 22 passing. The first unfiltered compiler library run was interrupted before a
summary and is not a baseline; the later run with exclusions is described below. `failset.py` caches by source and Cargo
arguments, not the fallback environment, so its cache must be cleared or
separated between the on and off runs.

The same two fallback settings were surveyed with `failset.py run -- -p
tcl-registry --test <target>` for the following targets (passing/failing):

| Target | Fallback on | Fallback off |
|---|---:|---:|
| dialect_oracle | 3/0 | 3/0 |
| it_2 | 17/0 | 2/15 |
| it_3 | 138/2 | 41/99 |
| it_4 | 148/4 | 30/122 |
| it_5 | 39/2 | 3/38 |

Fallback-on integration failures, also possible bugs or stale expectations:

- `it_3`: `registry_commands::spec_structure::http_header_value_subcommand_takes_one_arg`, `registry_commands::trait_membership::operator_commands_are_pure`.
- `it_4`: `keyword_abbreviations::every_minimal_prefix_round_trips_to_its_keyword`, `tcltest_specs::c_harness_commands_are_registered_and_version_gated`, `tcltest_specs::c_harness_commands_are_version_gated`, `tcltest_specs::tcltest_and_harness_commands_are_never_in_irules_or_iapps`.
- `it_5`: `dialect_profile::irules_banned_commands_lack_the_irules_bit`, `dialect_profile::operator_heads_carry_the_trait_and_follow_the_profile_shape`.

See the follow-up below for isolated reruns and the other registry targets.

### Follow-up baseline evidence

The other registry integration targets `family_surface`, `install_contract`
and `package_protocol_oracle` pass with both fallback settings (4, 2 and 3
respectively). The registry doctests pass 6/6 with the fallback on; with it
off, four pass and the examples for `CapturedLifecycleSpec::select` and
`CommandRegistry::invocation_completion_route` fail.

The 285 library failures whose original logs showed `PoisonError` were rerun
one at a time with the fallback off; every one directly panicked because no
command surface was installed. Another 589 tests directly showed that panic
in the original run. The remaining failed library test,
`model::registration::tests::a_synced_source_registers_and_retires`, passed
in isolation and may be affected by shared-state timing: unlike adjacent
source-mutating tests, it does not take the `SYNCING` mutex. All 274 failed
`it_2`–`it_5` tests were rerun individually with the fallback off and each
panicked because no command surface was installed. Failure alone does not
identify which narrower surface should be installed.

Compiler filtered baseline, with the same `failset.py` command and both
fallback settings: `bounded_set::tests::` passed 4/4, and `cfg::tests::`
passed 22/22. The substring filter `completion::tests::` also selected
`interprocedural::completion::tests`; six such tests failed with the fallback
on (nine passed), and ten failed with it off (five passed). Their names are in
the per-run logs and the result does not by itself attribute those tests to
item 249's model lattice.

For values, `failset.py run -- -p tcl-compiler --lib tcl_expr_eval::tests::`
passed 90/90 with fallback on and 88/90 with fallback off. The failures
`command_substitution_evaluates_through_the_nested_service` and
`string_ordering_uses_selected_native_units_and_jim_equality_uses_bytes`
each directly panicked for an uninstalled registry in isolated reruns.

Further compiler IR surveys used `failset.py run -- -p tcl-compiler --lib`
with the filters `cfg_layout::tests::`, `ir::tests::`,
`procedure_identity::tests::`, `source_bpf_command::tests::` and
`lattice_rebase::tests::` under both fallback settings. The first and third
filters passed both settings (5/5 and 2/2). The `ir::tests::` filter passed
42/42 with fallback on and 39/42 with it off. BPF tests were 6/7 and 0/7;
rebase tests were 3/5 and 0/5, on and off respectively. Individual reruns of
the 15 fallback-off failures found 14 direct uninstalled-registry panics.
The fifteenth, `ir::source_bpf_command::tests::closed_bpf_effects_refuse_over_budget_scalar_tree`,
failed independently on `$arr([step])` and is a possible bug or stale
expectation. The other fallback-on failures were
`lattice_rebase::tests::offset_zero_body_is_identical_under_a_pure_shift` and
`lattice_rebase::tests::rebase_shifts_return_value_word_site`.

The six fallback-on `interprocedural::completion` failures are:

- `interprocedural::completion::tests::a_body_of_commands_that_complete_completes`
- `interprocedural::completion::tests::a_callee_counts_as_defined_only_where_its_definition_surely_ran`
- `interprocedural::completion::tests::a_rebound_or_declared_head_states_no_completion`
- `interprocedural::completion::tests::original_completion_declines_missing_foreign_native_and_mutated_headers`
- `interprocedural::completion::tests::original_completion_keeps_alias_prefixes_defaults_and_child_horizons`
- `interprocedural::completion::tests::original_completion_retains_selected_jim_formal_binding_strategy`

The existing `tcl-compiler-it` `it_3` target filtered by `tcl_expr_eval::`
passed all 73 tests with fallback on and off. These tests install surfaces
through their integration harness, so the passing off-run does not establish
that each individual test is registry-independent.

The compiler model filters `bounded_set::tests::`, `analyses::tests::` and
`analyser::input::tests::` passed 4/4, 4/4 and 5/5 respectively with fallback
on; with it off the first two passed and all five input tests failed.
`side_effects::tests::` passed 47 and failed two with fallback on; it passed
18 and failed 31 with fallback off. All 36 failures from the input and
side-effects off-runs independently panicked for an uninstalled registry.
The fallback-on side-effect failures are
`namespace_place_storage_scope_requires_the_selected_domain_before_static_reporting`
and `pure_command_mutator_subcommand_downgrades_purity`; these are possible
bugs or stale expectations, not diagnosed here.

A registry candidate deletion is the `effective_semantics` test asserting
`Arc` identity across a snapshot and its source registry. The documented API
promises reuse and invalidation within one registry, but no cross-clone
identity guarantee was found. The separate same-registry cache tests retain
their documented assertions. The owner should confirm that distinction.

A full `tcl-compiler --lib` fallback-on run with `RUST_MIN_STACK=67108864`
and the handover's known nested-if test skipped aborted before its summary.
A serial filtered rerun identified
`depth_guard::tests::proved_structured_bodies_fit_the_shared_stack_budget` as
an independently reproducible stack overflow. The aborted run is not a
failset baseline; the overflow may be a real bug or an environment-sensitive
stack-budget failure.

## Registry ledger recovery

An uncommitted per-test draft was accidentally overwritten. The current table
was reconstructed from the saved baseline logs and review sheets, with its
2,354 test names and baseline outcomes checked. At least 89 earlier category assignments could not be recovered exactly
and remain open;
the current counts are not directly comparable with the pre-incident draft.
The reconstructed table and module rollup have an intermediate backup under
`/tmp/tcl-split-registry-backup/`; validate them again before treating either
as a completed partition.
A subsequent serial depth-guard run, excluding the confirmed overflow, was
interrupted while `depth_guard::tests::the_analyser_stops_at_the_shared_cap`
was still running after three minutes. It did not produce a complete summary.

The compiler library failset with four test threads, the entire `depth_guard`
group and the handover's known nested-if test excluded completed: fallback on
4,506 passed, 813 failed, one ignored and 10 filtered; fallback off 1,600
passed, 3,719 failed, one ignored and 10 filtered. The named failsets are
`/tmp/tcl-split-compiler-full-on-skipdepth.fail` and
`/tmp/tcl-split-compiler-full-off-skipdepth.fail`. They are limited to this
checkout and environment; the excluded tests need separate treatment.

All 1,923 compiler fallback-off failures whose whole-run output showed a
poisoned mutex were rerun individually: 1,922 directly reported an uninstalled
registry; `analyser::state::tests::analysis_entries::unavailable_overlay_is_retained_before_every_analysis_walk`
passed in isolation. The other 24 failures without an uninstalled-registry or
poisoned-mutex message still failed when individually rerun. The named
[compiler baseline](compiler-baseline.tsv) records the fallback flags and
individual diagnoses; it does not establish registry independence for tests
that passed.

The `tcl-compiler-it` `it_3` target filtered by `signature_scan::` passed
61/61 with the fallback both on and off. Its harness installs surfaces; this
result does not establish that individual tests avoid registry reads. One of
the 61 exercises generic iRules formal-binding semantics and needs the same
subject-based ownership review as the other tests.

The native-plan inventory also reviews `representation_plan`, `target_contract`
and `codegen_helpers`: 50 `a` candidates and two unresolved provenance-fixture
tests. The six target-contract tests belong to model under design 11 O9; the
registry-key example needs an integration harness to avoid a model dev-edge.
All 52 passed the compiler aggregate runs with both fallback settings.

For item 293, the `f5-cli --lib` filters `source_event_tests` and
`explain_flow::tests::` were surveyed with `scripts/dev/failset.py` and both
fallback settings (different test-thread arguments avoid the environment-blind
cache). The source-event test passed with the fallback on and failed directly
for an uninstalled registry with it off; both flow tests passed both runs.
The source-event test therefore needs an integration harness if moved. All
three assert private helpers, and equivalent public report observations remain
unverified.

The compiler aggregate also failed `backend_registry::tests::an_intrinsics_guard_domains_add_its_familys_to_its_dispatch_dependencies` with the fallback enabled:
`InfoCommandsResolve` did not carry the expected variable-trace domain. This
is a possible guard-contract bug or stale expectation, not yet diagnosed.

Item 117a remains in progress. Its native-model ledger lists 62 pending
modules; a preliminary cross-inventory finds 324 registry-test rows in 55 of
them, plus 72 broader test rows across 14 split or coupling modules.
They have not been assigned to model or registry: each module can split
runtime protocol from spec-reading code, and the remaining modules and other
consumers need a census. These rows duplicate the item 264 inventory as
ownership questions, not additional tests.

A separate test-quality issue: `a_tk_range_applies_under_the_ambient_wish_placement`
checks that W120 is absent after its `diags` helper has already filtered W120
out. That assertion cannot detect a missing-require warning; the W150 assertion
in the same test is unaffected.

The current compiler aggregate has two optimiser tests that failed with the
fallback both on and off, and also failed in isolated fallback-off reruns:
`optimiser::elimination::source_purity::tests::actual_jim_procedure_purity_does_not_borrow_logical_summary`
and `optimiser::method_barrier::tests::actual_jim_dispatch_purpose_preserves_unknown_reachability`.
Both fallback-on logs show an `Option::unwrap()` on `None`. These are possible
bugs or stale expectations; the cause is not yet established.

### Registry it_5 named baseline at cb100edb

A clean detached worktree and isolated target ran `CARGO_INCREMENTAL=0` with
`TCL_REGISTRY_TEST_INSTALL=1 python3 scripts/dev/failset.py run -- -p
tcl-registry --test it_5 -- --test-threads=1` and with an empty fallback and
`-- --test-threads=1 --color never`. The runs produced 39 passed / 2 failed
and 3 passed / 38 failed respectively. `cargo test -p tcl-registry --test
it_5 -- --list` identified all 41 names; the per-test sheet joins those names
to the failsets. The empty run uses different arguments because failset cache
keys do not include the environment. Batch failures do not establish an
individual cause; prior isolated fallback-off evidence is retained.

### Registry it_2–it_4 named baselines at 7bb9692f

In a clean detached worktree with an isolated target and `CARGO_INCREMENTAL=0`,
each shard ran `TCL_REGISTRY_TEST_INSTALL=1 python3 scripts/dev/failset.py
run -- -p tcl-registry --test <shard> -- --test-threads=1`; the empty
fallback run added `--color never` to the test arguments to avoid reusing
the environment-insensitive failset cache. The respective on/off results were
17/0 and 2/15 for it_2, 138/2 and 41/99 for it_3, and 148/4 and 30/122 for
it_4 (passed/failed). `cargo test -p tcl-registry --test <shard> -- --list`
provided the 309 exact IDs joined to the per-test sheet. Six it_3 textutil
IDs were corrected to include their `textutil_submodule_vs_umbrella` module.
Batch failures do not by themselves establish the cause; previous isolated
fallback-off evidence remains in the sheet.

### Registry library test identity check

Compared the 1,986 non-integration, non-doctest per-test IDs with the `test
<name> ...` result lines in each saved registry library baseline log,
`/tmp/tcl-split-registry-on.log` and `/tmp/tcl-split-registry-off.log`. Both
sets match exactly with no missing, extra or duplicate IDs. The parser accepts
the `- should panic` annotation, which is present on one test. This validates
the census identities, not the proposed owners or public rewrites.
The per-test flags also agree with those saved batch results: 1,978/8
passing/failing with the fallback on and 1,111/875 with it empty. One empty-
fallback batch failure, `model::registration::tests::a_synced_source_registers_and_retires`,
passed on isolated rerun; its row retains both observations.

### Authored descriptor constructor fixture

At `b07104cb`, the exact registry library test
`commands::closed_evidence::tests::no_closed_row_overrides_an_authored_fact`
passed in separate processes with `TCL_REGISTRY_TEST_INSTALL=1` and empty.
It calls both authored Tcl and Tcllib descriptor constructors and has no
explicit installer in its test body. The public Tcl aggregate adds the
`closed_evidence::apply` pass, which source inspection shows patches static
descriptors. This evidence does not establish that all transitive constructors
never read an environment registry or that future extracted exports exist.
The commands used `CARGO_INCREMENTAL=0`, an isolated target, and
`python3 scripts/dev/failset.py run -- -p tcl-registry --lib
commands::closed_evidence::tests::no_closed_row_overrides_an_authored_fact
-- --exact`; the empty-fallback run added `--color never` to avoid the
environment-insensitive failset cache.

The direct probe `expr {18446744073709551615 + 0}` returned `-1` in pinned Tcl 8.4.20 and Jim 0.84-15-g2f8e155. Tcl 8.5.19, 8.6.18, 9.0.4 and 9.1.0 returned `18446744073709551615`. This confirms the Tcl 8.4 native result behind the recorded declined-fold failure. The Rust C Tcl test stops at that failure, so its later releases still lack an evaluator result from that run.
