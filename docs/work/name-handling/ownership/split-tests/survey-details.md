# Detailed survey snapshot

**Later evidence supersedes parts of this snapshot.** The [owner answers](decisions.md#owner-answers-1-december-2026) establish that compiled `EnvironmentRegistry` reads do not require an installed registry or an `-it` target. Statements below that assign such a target solely for an environment read are historical and need per-test reconciliation. Pinned Tcl 8.4–9.1 and Jim interpreters were subsequently installed: the values C Tcl oracle fails on Tcl 8.4 `18446744073709551615 + 0`, and the Jim oracle passes; earlier missing-oracle/skip descriptions below are superseded. Registry P1 also changed the installation contract and integration paths; see [P1 reconciliation](registry-p1-reconciliation.md). Use the [current survey summary](README.md) and per-test records for later counts and results.


Status update: 264a completed on 2 December 2026. References below to paused P04–P12 packages describe the historical survey snapshot; their moves remain outside this task, and both recorded alternatives stay unselected pending individual reconciliation.

This preserves the detailed notes from the earlier README. Source locations are historical where later commits moved tests; in particular `e0cce729` subsequently moved P08 lowering tests, and `c109f597` completed the P07 remainder. Consult the per-test ledgers for current overlap evidence.

# Crate split test survey — incomplete draft

These inventories are **not yet mechanical move lists**; counts below are
snapshots during review. A later P04 commit `a80d3ca1` changed or removed 51 analyser source paths after these surveys; current-source locations and counts that refer to those paths require reconciliation. Baseline results remain historical and do not establish a current test location. P08 commit `39bbac79` subsequently changed or removed CFG-builder source tests: the lowering inventory contains 256 P08 CFG-builder rows. At that commit none has its recorded test function at its original source path; 236 have same-named functions in the P08 integration tree and 20 have no same-named function found there. Name matches alone do not prove test equivalence or choose a target. The other 315 P08 `lowering/*` rows are outside those changed test paths; no destination is selected here. The later P04 commit `e5779829` changed
23 diagnostics rows that previously named current compiler-source functions;
15 have an exact-named P04 function, but equivalence is unverified. Their
status is now marked as a historical source snapshot in the detail ledger. They retain unknown
subjects, candidate public observations and unresolved destinations. No source
or test files were changed. See [baseline and audit evidence](baseline-and-audit.md)
and the named [compiler failset](compiler-baseline.tsv) for commands, results,
isolated failures and recovery of the registry draft.
The analysis 255 inventory joins 320 unique source-module and test-name matches
to the named compiler lib failure baseline; unmatched outcomes remain unknown.
A zero flag means no failure was recorded, not that a test passed.
A separate join to saved full-lib result lines identifies both-mode outcomes
for all 633 analysis rows, including 313 passes. Two duplicate leaf names
were resolved using their source modules.
The saved source-baseline join identifies outcomes for 564 diagnostics rows,
including 315 passes in both modes and one ignored test; 23 of those source
locations changed in the later P04 commit.
It also identifies outcomes for all 1,230 current-source unit rows, including
193 passes in both modes; three `shimmer/mod.rs` rows match the compiled
`shimmer::tests` module path.
The binding inventory joins saved full-lib outcomes for 1,227 source rows;
the remaining source test was excluded from those runs. Its 86 integration
rows are a separate population.
The named [compiler integration it_4 baseline](compiler-it4-baseline.tsv)
records both fallback modes, including the one filtered depth-stress test.
Fifty matched diagnostics failures also reproduce in
[isolated exact-test runs](compiler-it4-p03-diagnostics-isolated.tsv).
Eleven matched unit failures reproduce in
[separate exact-test runs](compiler-it4-p07-unit-isolated.tsv).

| Extraction | Draft count and package | Open boundary |
|---|---|---|
| Registry 264 | 2,354 tests (source census verified): 1,975 a, 256 b, 92 candidate b, 2 c and 29 unknown; provisional sizing cohorts of 810, 432, 336 and 438 tests plus 338 outside; these are target-prefix counts, not approved work packages | Per-test surface, install choice and remaining package assignments need review. The outside rows span multiple owners and cannot form one crate-specific package. |
| Values 280 | 191 counted inventory rows: 106 a, 81 b and 4 candidate b; one expanded 79-test candidate package: a 75-test base (two lattice units and 73 evaluator integrations) plus three native-arithmetic and one formatter integration candidates; seven SCCP client references are non-counting | 100 source tests overlap paused P12; 12 client-subject tests stay with their owners. Three additional evaluator tests include C Tcl and optional Jim oracle coverage; 264a baseline and overlap are unknown. Fresh runs under both fallback settings pass three tests and fail the C Tcl oracle test because no C Tcl reference interpreters are available; the Jim test may skip. The formatter passes its exact test under both fallback settings; its proposed installer removal and post-split fixture remain unverified. The proposed package is below 400 tests. Fifty-two integration rows also have conditional source-unit alternatives. Source tracing finds no registry data lookup in their exercised paths: four use formatting only; the other 48 use default-dialect parsing and evaluation, which bypass the selected-dialect registry lookups. Some evaluator values use registry-core types, which is a separate dependency question. All 52 currently call the shipped installer; removing it could change installer-failure behaviour, and the rewritten fixtures and extracted-crate build remain unverified. |
| Model 249/275–277 | 254 original source census rows (excluding nine additional item-285 iRules rows), 51 located in integration harnesses and two historical names unlocated; 109 a, 1 b, 113 candidate b and 31 unknown among those original candidates. Thirteen additional integration record and FixSafety candidates and one non-counting registry enum cross-reference are inventoried. | The detail contains 263 current rows, of which 117 are outside this split under item 285. Twenty-four nonpaused model unit candidates have source-proved public observations, including thirteen FixSafety and side-effect record rewrites that omit a disconnected installer; those rewrites are not executed. Ten side-effect record candidates and one non-counting registry enum client pass both filtered fallback surveys; all three FixSafety candidates pass both recorded it_4 baseline modes. Model, binding and analysis share other subjects; no model-it package is established yet. |
| IR 252 | 92 counted rows: 48 a, 38 b and 6 unknown, including one already-moved P13 cross-reference and six independent word-expression candidates; 24 nonpaused registry-free unit candidates and one P13 integration rewrite need generic fixtures; 25 lowering, binding, BPF and SSA cross-references are not counted | P11 module overlaps retain both candidate targets; five cfg-layout tests belong to lowering, and private and BPF boundaries remain open. The integration candidates need a size exception. The registry-free unit fixtures name tcl_lexer::Span, which existing production CFG types also expose. Design 06 omits the direct normal tcl-lexer dependency needed to retain that API as written; the owner must add it or establish an equivalent production path, without a test-only dev-edge. Three independent word-expression tests fail assertions in both fallback modes; the Tcllib pass may skip its corpus. |
| Native model 117a | 396 cross-inventory references, including 324 in 55 pending modules; 306 tests are excluded from 117a moves, 32 model tests are candidates (12 a, 20 b), and 58 references remain unresolved | The 12 unit and 20 `tcl-native-model-it` candidates have provisional per-module paths and need a package-size exception. The unresolved cases need method-owner, mixed-subject or fixture-corpus decisions. These rows duplicate registry inventory, not its count. |
| Analysis 255 | 633 rows: 391 a, 22 b, 130 candidate b, 0 c and 90 unknown; 630 are in the 15 design module roots | The 307 rows naming analysis-it in target_analysis_candidate overlap paused modules; four additional registry-reader references need reconciliation: three are conditional private analysis-helper cases and one is a syntax/registry subject with only a hypothetical analysis fixture; nonpaused private-helper cases also remain unresolved, and 43 nonpaused unit candidates need dependency review. No package is approved. |
| Optimiser 284 | 243 source tests: 75 a, 54 b, 72 candidate b, 24 c and 18 unknown; 337 existing P07 integration rows in a separate overlap inventory; 20 independently reviewed optimiser-depth integration candidates are additional b? rows, with a baseline recorded below; 24 additional it_4 integration references include 21 optimiser candidates and three analyser/VM cross-owner cases, all unverified b?; 96 it_5 optimiser-coverage references include four non-counting shimmer analysis tests and mixed-owner GVN, procedure and F5 cases; the remaining optimiser observations are unverified b?; none of the 140 independent compiler-it references has an exact or leaf-name match in the P04–P12 compiler-lib ledger (external-suite and patch history remain unverified) | P07 targets remain unselected; package destinations and broader integration coverage need review. |
| Diagnostics 257 | 3,606 surveyed rows, including 23 source locations now stale: 116 a, 1,054 b, 1,034 candidate b, 760 unknown and 642 paused rows unreviewed; 98 additional historical names unlocated | Hypothetical 500/552-test cohorts include 689 unresolved-target candidates; strict filtering leaves 363. Deduplication and ownership review remain open. |
| Native planning 256/283 | 179 mixed inventory rows: 91 a, 43 candidate b and 45 unknown; includes completed P13 tests and other proposed owners | P11 overlaps retain both targets. Public proof surfaces and private fixtures need owner decisions. |
| Binding 253 | 1,228 source rows and 86 integration rows; many have partial fixture or public-equivalence review | A 22-test public source group is planning-eligible; 20 consumer-harness tests remain unresolved. Two admission tests are additional registry-free unit candidates, pending harness portability. A bounded scan found no missing literal tests in 21 source roots; `ssa::uses`, macros, generated tests and indirect fixtures remain outside that scan. Final build and transitive overlap reconciliation are incomplete. |
| Unit 258 | 1,230 historical source-census rows: 411 a, 189 b, 262 b?, 1 c and 367 ?; 39 separate moved P07 rows comprise 25 a, 5 ? and 9 unreviewed; 30 source-view cross-references are not counted | Two disjoint hypothetical `tcl-unit-it` cohorts size at 571 and 639 tests; all 1,299 ledger rows carry P07/P09–P12 overlap labels and placement remains unselected. 11 direct iRules tests and 9 connection-scope owner-pending tests stay outside the cohorts. |
| Compile 292 | 546 recorded rows: 9 a candidates, 3 b, 19 b?, 1 c and 514 unknown; includes five non-counting cross-references, and seven rows with unverified authorship are omitted | Mixed historical source survey, not 546 eligible compile-driver tests: many rows describe emitter, inliner or other no-driver subjects. Paused codegen and VM remainders remain excluded from current work. |
| Lowering 254 | 1,063 unique rows: 1,003 current source-test rows + 25 P13 rows + 4 dialect-threading tests + 7 span-boundary tests + 23 cfg integration tests + 1 real-jobs cross-owner reference. The cfg rows have no P08 module-level overlap under item264a’s source-path definition. Five registry-free lane tests are b source-unit candidates, raising the provisional cohort to 65 (34 -it + 31 source-unit). Seventeen registry-backed cfg tests remain b? outside that cohort pending the stable build_cfg/build_cfg_codegen/cfg_layout API path; one SpecTcl mixed-owner test and the separate real-jobs row remain excluded. Source scan found no missing step-09 declarations in the checked file families | A 65-test nonpaused cohort is provisional and needs a size exception: 34 distinct `-it` candidates (23 P13 plus four dialect-threading and seven span-boundary lower-output tests) and 31 current source-unit candidates; two separate P13 `def_use` integrations remain unassigned due above-owner fixtures. |
| Other scheduled splits | KCS help 293: no direct moving tests found; F5 explain 293: three private-helper candidates, no confirmed public moves | Caller cross-references do not count as package members. Both proposed harnesses are below 400 tests. |

The [optimiser integration baseline](optimiser-integration-baseline.tsv) records exact test outcomes for all 140 independent inventory references at `bec83429`: 98 passed and 42 failed in both fallback modes. The 20 `optimiser_depth` tests had 11 passes and nine failures; the 24 inventoried `it_4` tests had 21 passes and three failures; the 96 `optimiser_coverage` tests had 66 passes and 30 failures. These are possible bugs or stale expectations. One representative test, `optimiser_depth::elimination_o107_dead_code_after_return`, was rerun exactly and failed in both modes at line 128: O107 count 1 versus expected 2, without NOT_INSTALLED. The other failure causes have not been isolated. All runs used `CARGO_INCREMENTAL=0`, an isolated target, and `python3 scripts/dev/failset.py run -- -p tcl-compiler-it --test <it_3|it_4|it_5> <filter>`; empty-fallback runs set `TCL_REGISTRY_TEST_INSTALL=` and added `-- --test-threads=1` to separate failset caches. The initial `it_4` on filter `optimiser::` also matched paused P07 tests; the off survey used the narrower `optimiser::nested_reads_and_writes::` and `optimiser::rewrite_barriers::` filters. The recorded 140 rows contain only the independent tests. Later P08 changes are not covered by this pinned baseline.

At `3ff2e0c`, all 73 independent `it_3::tcl_expr_eval` integration tests passed with fallback enabled and empty. Raw libtest output listed every exact `tcl_expr_eval::<name>` ID in both modes; those IDs and the pinned commit are joined into the values per-test inventory. The existing inventory `test` labels include a synthetic `tcl_compiler_it::` prefix and are not the libtest filter spelling. Runs used `CARGO_INCREMENTAL=0` and `python3 scripts/dev/failset.py run -- -p tcl-compiler-it --test it_3 tcl_expr_eval::`; the empty-fallback run set `TCL_REGISTRY_TEST_INSTALL=` and added `-- --test-threads=1`.

Five additional binding integration references were run individually in both
fallback modes at `37dbc8d0`. Three passed in both.
`semantic_identity_answer::deleted_procedure_fixture_has_a_fresh_identity_after_recreation`
panicked at line 35 with `positioned original command`, and
`semantic_identity_answer::rename_fixture_uses_one_identity_for_moved_command_and_another_for_new_name`
panicked at line 119 with `q after the rename`, in both modes. These are
possible bugs or stale fixture expectations; neither panic was NOT_INSTALLED.
The ten runs used `CARGO_INCREMENTAL=0`, an isolated target, and
`python3 scripts/dev/failset.py run -- -p tcl-compiler-it --test <suite>
<exact-name> -- --exact`; empty-fallback runs added `--color never` to avoid
reusing failset cache entries. Details survive in `/tmp/split-binding-{deleted,rename}-{on,off}-details.log`.

The `side_effects_binding::` isolated surveys at source key `a458a9e3cfa76466` each reported 59 passes and 9 failures under fallback enabled and empty. The failed tests in both runs were `binding_builtin_rename_away_then_redefine_is_proc`, `binding_proc_call_rename_call`, `binding_proc_named_like_mathfunc_is_proc_not_builtin`, `binding_rename_deletion_is_opaque_not_error`, `binding_rename_on_both_arms_agrees`, `binding_undefined_name_is_opaque`, `binding_user_proc_is_proc`, `module_scan_dynamic_rename_in_proc_distrusts_everything`, and `module_scan_nested_rename_in_proc_is_caught`. All failed with assertion panics. Logs: `/tmp/split-model-effects-on.log` and `/tmp/split-model-effects-off.log`. The runs used `CARGO_INCREMENTAL=0`, target `/workspace/tcl-split-model-target`, and `python3 scripts/dev/failset.py run -- -p tcl-compiler-it --test it_3 side_effects_binding::`; the fallback-empty run added `-- --test-threads=1`.

### Item 258: hypothetical integration cohorts

These module groups are disjoint sizing sketches for `-it` harnesses. They are
not approved destinations or move lists. Every cohort retains paused 264a
alternatives and has **no placement selected**.

| Cohort | Whole modules | Current source tests | Registry readers / other | Illustrative harness | Risks and exclusions |
|---|---|---:|---:|---|---|
| A | `taint`, `shimmer`, `interprocedural` | 571 (133 a, 99 b, 183 b?, 156 ?) | 506 / 65 | `rust/tcl-unit-it/tests/cohort_a.rs` | P09/P10/P12 overlaps; private source-proof helpers and unresolved public equivalence remain. Nine registry-free call-target wrapper tests have a shared tcl-syntax naming candidate and retain P10 alternatives; excluding them leaves 562 tests (506 registry readers / 56 other). |
| B | `var_escape`, `compilation_unit`, `unit_scope`, `gvn`, `object_types`, `optimiser`, `taint_interproc`, `body_analysis_capsule`, `source_graph`, `lattice_rebase` | 639 (267 a, 88 b, 80 b?, 203 ?, 1 c) | 503 / 136 | `rust/tcl-unit-it/tests/cohort_b.rs` | P07/P10/P11/P12 overlaps; object-types owner and optimizer-scan versus pass boundary need review. One word-substitution test is a binding/unit cross-owner candidate and retains P12 alternative. If the single `c` candidate is deleted, this cohort is 638. |

Counts cover current source tests by whole module, including unresolved rows;
registry readers are routed to a hypothetical `-it` harness and not a
`tcl-unit` crate-unit target. The 11 direct iRules connection-scope tests are
excluded from item 258. Nine other `connection_scope` tests remain outside
these cohorts pending the item 391 handle-lifetime owner decision. The 39
already-moved P07 rows and 30 source-view cross-inventory references are not
counted again. The paused P07/P09–P12 overlaps retain both target alternatives
without selecting a destination.

Paused 264a P04–P12 module overlaps record both candidate targets without a
selection. The database rename in item 286 starts in the explicitly excluded
`tcl-lsp-db`; the named LSP-side crates and paused codegen and VM remainders
are outside this survey. The requested `build_atlas.py` was absent in this
checkout. Small packages are recorded as exceptions rather than padded with
unrelated tests.

The recorded owner answers settle the placement policy. Test-level holds remain
where source assertions cross owners, public equivalence is unproved or a narrower
installation has not been replayed. [Owner answers](owner-questions.md#owner-answers-2-december-2026)

The scope recheck found no additional independent extraction with existing tests to
partition. Item 118a already moved the schema and its tests. Item 118b generates
the existing BIG-IP model. Item 291 retains the VM as one crate for the planned
move. Item 307 creates the image generator and changes how libraries ship their
data. Existing library coverage remains in the registry inventory. Items 288–290,
294, and 315–317 derive from the excluded LSP and explorer work. The remaining
reviewed items in 301–306, 311–314 and the SpecTcl 3 plan cover model, consumer
or tooling changes. Item 301 mentions a future F5 dialect crate, while the
item 264 extraction design assigns the F5 build, execution, and command rows
to distinct owners and defers that crate. Use item 264's explicit row owners
for this partition. [Registry extraction design](../../../../design/registry/registry-split/03-extract-crates.md)

 For item 293, the
F5 source-event helper test reads the registry through its fixture; the two
flow-helper tests do not show that dependency in the focused runs. All three
have exact candidate homes and fixture limits. See the [F5 ledger](../split-tests-f5-explain-293-tests.tsv).

For registry 264, the 29 unknowns include private cache and attachment
invariants, historical parity gates, fixture-only evidence and shipped-list
ownership. The closed-evidence invariant also spans the core
mechanism and private tables moving to individual surfaces: an unchanged
core unit would create forbidden reverse dependencies. Its owner must preserve
per-surface authored-fact checks and the unmatched-evidence check without
widening visibility. The debug install fallback currently calls the shipped installer from
registry core, but the split moves it to catalogue and forbids the reverse
dependency. An owner must choose how that automatic fallback is supplied or
replaced; pre-installing in the test would not verify the same contract. The 92 candidate rewrites need public-equivalence or destination
decisions, including compiler predicates, resolver sweeps and executable
doctests. The 338 rows outside the four provisional cohorts span catalogue,
dialect and library owners, native-model candidates and test-support owners;
they do not form one crate-specific integration package.

Five Tcl channel-option tests directly use `tcl-native-model::InvocationDialect`, and versioned channel list validation uses it as well. Design 03 assigns the channel data to the Tcl surface but does not list that dependency. The owner must settle validation ownership and an allowed production dependency or existing grammar helper before assigning those tests; a test-only dev edge is not allowed.

The four registry cohorts are sizing groups, not confirmed crate packages.
P1 needs a separate registry integration harness that owns installation and
environment seeding. P2 needs both Tcl surface-unit and separate integration
homes; compiled-environment readers still need an allowed owner or harness.
P3 and P4 span multiple owners, including item 117a candidates, and require
per-test owner, export and fixture decisions before they can be split into
crate-specific packages without forbidden dependency edges.

The registry cohort counts are useful for splitting work, but are not approved
crate packages:

- P1: 810 registry-integration candidates (779 a, 19 b, 12 b?). This includes
  65 installed taint, trait, timing and stamp fixture candidates. The
  uninstalled-read contract test requires process isolation from
  catalogue installation; 12 public rewrites and generic destination paths
  remain unproved. Thirty-five dialect-detection rows explicitly need no
  command-surface install; three package-protocol oracle rows have untraced
  downstream helper reads. The 72 public installed-reader cases described
  in the module rollup are a smaller candidate, not proof of a common
  minimal install closure or a 400-test package.
  A separate 62-test argument-role candidate shares
  `tcl-registry-it/tests/registry_argument_roles.rs` and uses public registry
  observations with a shipped-catalogue fixture. Its narrower closure is
  unproved, it is below 400 tests, and the canvas binding case combines Tk,
  tcltest and bibtex data and needs cross-surface review. It is not yet an
  approved package.
- P2: 432 rows by primary target string: 216 Tcl surface candidates and 216
  integration-harness candidates. The surface
  group includes 37 TclOO grammar and 27 `if` tests;
  some TclOO fixtures read the compiled environment registry even without a
  command-surface install. The combined 432 is a sizing cohort, not one harness.
  The 16 clause-grammar tests are a smaller coherent candidate for
  `tcl-dialect-tcl-it/tests/clause_grammar.rs`: they share the public
  descriptor rewrite and shipped-install fixture. The harness, exact minimum
  closure and release-gated Tcl 9 `array for` coverage remain unverified.
- P3: 336 mixed-owner rows (287 a, 12 b, 15 b?, 22 unknown). Cross-inventory
  native-model ownership remains unresolved for some rows. Registry unit,
  installed integration and native-model
  candidates must not be combined solely to meet the package-size target; this 336-row sizing cohort is below the target range.
- P4: 438 registry-core-target candidates (406 a, 23 b, 6 b?, 3 unknown).
  Registry-free contracts, installed readers, compiled-environment readers and
  native-model alternatives need distinct fixture and owner decisions. The
  recorded fallback-off failure count is not an installation count.

The diagnostics cohorts are also sizing sketches: neither is a confirmed
package until diagnostic ownership, public fixture equivalence and
cross-inventory deduplication are resolved. The 35 W003 expression-operator
tests are a possible file-level starting group, not a confirmed package.
For unit 258, even the raw a/b subsets of the whole-module sketches are below
400 before excluding registry-free or cross-owner cases; the paused targets
and fixture gaps prevent selecting single-crate packages now.

Possible baseline bugs or stale expectations include the registry fallback-on
failures listed in the evidence file, the compiler BPF scalar-tree and lattice
rebase failures, and the native-plan intrinsic guard-domain expectation for
`InfoCommandsResolve`. Five CFG integration failures in both fallback modes,
four dialect-threading integration failures, two Jim optimiser failures and
the compiler depth-guard stack overflow also need investigation. The resumed
span-boundary suite has three assertion failures in both modes, including two
lowering candidates and an iRules diagnostic test; their names are in the
baseline evidence. Separately, a Tk test's W120 absence assertion is vacuous
because its helper filters W120 out before the assertion. These are findings,
not diagnoses.

The unit test `var_escape::slot_resolution::tests::slot_metadata_uses_registry_rooted_selection_and_refuses_unknown_heads`
also fails in both baseline modes. Its synthetic calls have no retained tokens,
and source inspection shows an early return for that condition before registry
selection; whether that explains the failure needs investigation.

The recorded P01 baseline also fails `e003_shadow_is_namespace_scoped`. Its
source starts with `namespace eval`, so `src.find("namespace eval")` is zero;
the subsequent assertion that an unsigned diagnostic offset is less than that
value cannot pass. The test does not establish which call was flagged.

`make prep-pr` failed on missing LSP smoke paths and a missing manifest row
at the surveyed base. The push was explicitly authorised with that gate bypassed; details are in the
[baseline evidence](baseline-and-audit.md#pre-push-gate-at-the-surveyed-base).
