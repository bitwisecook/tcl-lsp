# Crate split test survey: decisions on the open questions

Decided 1 December 2026 against the survey at `ecf981ee` ([README](README.md)).
Between `ecf981ee` and the base of this note (`73243bee`), one commit landed, and it touches none of the survey files, the
designs, `plan.md`, `AGENTS.md`, `deny.toml`, the xtask gates, or the
`value_transfer` and SpecTcl loader sources these decisions read. Nothing
below depends on a difference.

These decisions give homes and rules. They do not approve any move. The
inventories are still incomplete drafts. Candidate counts, `b?` rewrites and
proposed paths stay unverified until the follow-ups below are done. Where a
row overlaps a paused 264a package (P04–P12), both targets stay recorded and
neither is chosen here.

The settled rules that bound every decision are: tests check public
boundaries, contracts and oracle agreement ([AGENTS.md, *What tests test*](../../../../../AGENTS.md));
registry-reading tests leave generic crates for unpublished `-it` crates and
install surfaces through the public install API; no generic crate keeps a
`tcl-catalogue` dev-edge, and the rebuild set counts every dependency kind
([plan item 264, owner decisions (1)–(3)](../../plan.md)); visibility is
never widened for a test; and a test is moved, rewritten or deleted with a
reason under item 499.

What the gates enforce today: `deny.toml` wrappers on the `PROTECTED` crates,
applied to every edge kind, and fixed foundation-owner lists for
`tcl-native-model`, `tcl-source`, `tcl-names` and `tcl-bigip-schema`
(`rust/xtask/src/semantic_ownership/layering.rs`). In addition, the
`module-layers` gate keeps upward dev-dependencies in a shrink-only ledger
(`ownership/dev-edges.tsv`, which is empty today) and keeps test bodies out of
`test-support` (`module_layers.rs`, `upward_dev_edges`). The kind-aware
role gate of [04-dependency-hygiene](../../../../design/registry/registry-split/04-dependency-hygiene.md#the-gate)
is designed but not built. These decisions follow its role table, so they
will still hold once it lands.

## 1. Item 117b's shared kernel (`ConstOps`, `ConstValue`)

**Direction.** `ConstOps`, `ConstValue` and their closure stay in the
registry core as vocabulary, with vocabulary and implementation kept together.
The closure is `Needs`, `Representation`, `TargetSemantics`, `WorkUnits`,
`AnalysisContext`, `Budget`, `DeclineReason`/`Axis`, and the `ExactValue`
that `ConstValue` wraps. They do not go to `tcl-analysis` or `tcl-values`, and
no new crate is created for them. The same rule covers the other helpers that
per-command semantics call: `partial.rs`'s `FactView` projections, and the
`IterationSemantics` type and its operations. The `FOREACH`, `LMAP`, `FOR` and
`WHILE` statics are per-command and go to `tcl-dialect-tcl` under the existing
117b table.

**Rationale.**

- The design's three-kind test ([117-native-model, *117b: the evaluation move*](../../../../design/registry/registry-split/117-native-model.md#117b-the-evaluation-move))
  already classes `evaluate_literal` as vocabulary for this reason: the folds
  in `tcl-dialect-tcl` call it, and the surface-leaf rule (item 265;
  [04-dependency-hygiene, *Rules*](../../../../design/registry/registry-split/04-dependency-hygiene.md#the-gate))
  stops a surface from depending on `tcl-analysis`. `ConstOps` is in the same
  position. `commands/tcl/lsearch_.rs`, `commands/tcl/string_/constant_folds.rs`
  and the per-command files `builtins.rs`, `selection.rs`, `regex.rs`,
  `irules.rs` and `tcllib.rs` all call it, and all of them move to surface
  crates. The design's narrower test ("goes with the driver unless the trait
  signature names it") would put `ConstOps` in `tcl-analysis` and break that
  rule. The test is widened (see *Design changes*).
- `tcl-values` cannot own it. [04-tcl-values, *The crate*](../../../../design/compiler/crate-split/04-tcl-values.md#the-crate)
  puts `tcl-values` at rank 3 above the registry core, which it depends on.
  That settles 117's open question 3: the design's fallback ("otherwise it
  stays in the core") applies.
- `tcl-cmd-core` is the only design-approved lower owner for value types, and
  only for `ExactValue` and `Interval` (decision D-G, after Now 5). It is not
  chosen for `ConstOps` now, for three reasons. `ConstOps` brings analysis
  vocabulary with it (`AnalysisContext`, `Budget`, the decline reasons).
  `tcl-cmd-core` is a foundation crate that the runtime also links. And no
  design gives it that role. When D-G moves `ExactValue` down, `ConstValue`
  keeps wrapping it from the core, with no new edge, because the core already
  depends on `tcl-cmd-core`.
- Splitting vocabulary from implementation would gain nothing. `ConstOps` is
  1,349 lines, and its implementation is a budgeted adapter over
  `tcl-cmd-core` and `tcl-syntax` (its module doc: "every shipped evaluator
  *is* a call into the shared cores"). Both halves must be reachable from the
  surfaces, so both would land in the core anyway.
- `registry-axes`' `constant_owner_verdicts` names
  `rust/tcl-registry/src/value_transfer/const_ops.rs`. Keeping the file where
  it is needs no gate change.
- Name clash: `tcl-compiler`'s `analyses::ConstValue` (the SCCP lattice that
  item 280 moves to `tcl-values`) is a different type. 04-tcl-values' adapter
  "`ConstValue` ↔ `ExactValue`" refers to that one. This decision is only
  about `value_transfer::const_ops::ConstValue`.

**Affected tests.** Source: [117b per-test](../split-tests-tcl-analysis-117b-tests.tsv).

| Family | Tests | Install | Home |
|---|---:|---|---|
| `const_ops` | 22 | none (detached `AnalysisContext`, explicit budget) | stay: `tcl-registry` unit tests, `value_transfer/const_ops/tests.rs` |
| `iteration` | 2 | none (explicit plans and profiles; the tests build their own `plan(..)`, not the statics) | stay: `tcl-registry` unit tests |
| `partial` | 1 | none (explicit `FactView` values) | stay: `tcl-registry` unit tests |

All 25 are `a` in the registry 264 census. All pass in both fallback modes.
They read no installed surface, so they are outside the 264a set and need no
`-it` crate. The 22 const-ops references become "stay, no move". They no
longer wait on a kernel owner.

**Follow-up before mechanical use.**

- Seed 117b's classification ledger (117b work list step 1) with the widened
  vocabulary test, and record `const_ops`, `context`, `decline`, `partial`
  and the `IterationSemantics` operations as vocabulary rows.
- Update the 117b per-test TSV's `candidate_117b_target` for these 25 rows
  when the ledger is seeded. This note does not edit the TSV.

## 2. SpecTcl load-time derivation (`reference_body::derive`)

**Direction.** `reference_body` stays in the registry core. None of the four
mechanisms is needed: no injected trait, no hook registered by the entry
point, no new lower crate, and no deferred derivation. The derivation is not
the evaluator. It is a static, lexer-based scan that turns a pack's `proc`
text into a `DeclaredSemantics` declaration and a hook body, plus the
`SANDBOX_WORDS`/`MATH_FUNCTIONS` whitelist. The fold that later runs that hook
body is reached at analysis time through the core's `HookDispatch` and the
`PackHookHost` the entry point wires in. That path already keeps the
dependency direction.

One production change goes with this decision. `derive`'s two hidden reads of
the process-global registry (`cache::default_registry().get("dict")` in
`dict_runs_a_script` and `.get(command)` in `takes_a_callback`) become a
lookup that the caller passes in. The loader already receives its
`SurfaceSet` from its caller and passes it through. That makes derivation use
the surfaces the pack is being loaded against, not whatever the process
happens to have installed. The reason is production correctness, not tests,
and no visibility is widened.

**Rationale.**

- Under 117's three-kind test, `derive` is not a driver: the loader
  (`tcl-spectcl/src/loader/reference.rs:116`) and Spec Studio (`is_derived`)
  call it, not only the analysis layer. Its output is spec vocabulary (a
  `SemanticsDeclaration::Declared`). Its inputs are `tcl-lexer`,
  `tcl-syntax`, `const_ops::Needs`, `declared` and `route`, all of which are
  core or foundation. It is also not per-command semantics. So it is
  vocabulary, and it stays in the core.
- Its two registry reads are lookup, and "lookup is the core's"
  ([117-native-model, *117b*](../../../../design/registry/registry-split/117-native-model.md#117b-the-evaluation-move)).
- The integration design puts `tcl-spectcl` above the core and beside the
  compiler, never below it. It takes its `SurfaceSet` from its caller and
  never depends on the catalogue ([compiler–analyser–SpecTcl integration, *The dependency rule*](../../../../design/compiler/compiler-analyser-spectcl-integration.md#the-dependency-rule)).
  Moving `derive` to `tcl-analysis` would need a `tcl-spectcl` → `tcl-analysis`
  edge, or one of the indirections above, for code that never evaluates
  anything. Rung 4 (the hook body) already runs only through `HookDispatch` →
  `PackHookHost` (same design, § 4 sequence).
- The options were rejected for these reasons:
  - Deferred derivation would move the `-evaluate` warnings out of pack load,
    and the loader's module doc says they belong there, on the merged
    commands.
  - An entry-point hook would add global mutable state with no benefit.
  - A new lower crate would hold one module whose dependencies already sit in
    or below the core.

**Affected tests.** The 13 `reference_body` rows of the 117b per-test TSV.

| Group | Tests | Install today | Home under this decision |
|---|---:|---|---|
| scan and declaration contracts | 9 | none (explicit definitions, local sandbox scan) | stay: `tcl-registry` unit tests |
| abbreviation-aware callback detection (`a_callback_is_found_under_any_abbreviation_the_command_accepts`, `what_the_scan_cannot_read_to_the_end_derives_nothing`) | 2 | Tcl core surface (`dict`/`lsort` option and subcommand tables) | `tcl-registry-it`, installing `tcl-dialect-tcl` with `tcl_registry::testing::install!` and passing that registry to `derive`. The subject is the core's derivation contract (decision 3, rule 1). The survey's `tcl-dialect-tcl-it` proposal is superseded. |
| whitelist sweep (`every_command_the_registry_knows_is_refused_unless_the_whitelist_lists_it`) | 1 | full shipped list | `tcl-catalogue`'s own `tests/` (decision 3, rule 3) |
| `expression_references_use_the_original_lexer_grammar` (`b?`) | 1 | none installed. It reads the compiled `EnvironmentRegistry` through `LexerConfig::for_dialect`. | unchanged: outside 264a (a compiled-environment read is not a registry read); stays an owning-crate test. See *Owner answers*. |

The explicit lookup takes away the two surface tests' dependence on the
process-global install and on the debug install fallback that owner decision
(1) retires. Their install requirement shrinks from "shipped registry setup"
to "the Tcl surface, passed in". It does not go to zero: what the two tests
assert is agreement with Tcl's real `dict` and `lsort` tables.

**Follow-up before mechanical use.**

- Change the `derive` signature and thread the loader's surface set into
  `derive_implementations`, with the `tcl-spectcl` and Spec Studio callers
  updated in the same change. That is engineering. The direction is decided
  here.
- Check the rewritten tests against their current results by name, with
  `failset.py compare`.
- Record the `tcl-dialect-tcl-it` → `tcl-registry-it` change in the 117b TSV
  when the rows are next edited.

## 3. Cross-surface and cross-crate tests

**Direction.** A test belongs to the crate whose public contract its
assertions check, not to the crates that only supply its data. The rules,
in order:

1. **Harness.** If that owner needs any surface installed, the test lives
   in the owner's `-it` crate (role `test`). That crate takes the surfaces the
   assertion names as dev-dependencies and installs them with
   `tcl_registry::testing::install!`. It takes the catalogue only when the
   assertion is about the shipped set or its closure is not yet known. In that
   second case, narrowing to named surfaces is a recorded follow-up. A test
   crate may take any surface and the catalogue as dev-dependencies
   ([04-dependency-hygiene, roles](../../../../design/registry/registry-split/04-dependency-hygiene.md#crate-roles)),
   so no forbidden edge is added.
2. **Within one surface.** A test of a single surface's own data stays in
   that surface crate. It takes only `tcl_registry::testing` and the
   surfaces that crate borrows from (rule 5 of the same design). If an
   assertion spans two surfaces and the subject is each surface's own data,
   split it into one test per surface rather than build a cross-surface
   harness.
3. **The shipped set as a whole.** A test of the shipped set (every
   command, every environment, catalogue closure, install identity across
   entry points) lives in `tcl-catalogue`'s own `tests/`. The catalogue
   depends normally on every surface, so its tests add no edge, and item
   264's done-when already counts `tcl-catalogue` in the rebuild set. A
   separate `tcl-catalogue-it` is not created: the survey uses both spellings,
   and they mean one destination. A test that also needs `tcl-spectcl` (for
   example, Jim's SpecTcl roster) cannot go there, because item 264 says
   `tcl-catalogue` must not depend on `tcl-spectcl` and owner decision (2)
   counts every edge kind. Such a test goes to `tcl-spectcl-it`.
4. **Across compiler crates.** If building the input needs a crate above the
   subject's owner (for example, analysing source to get a binding record,
   then asserting on the `tcl-model` record), the test goes to the `-it`
   crate of the highest crate it calls. Until that crate is extracted, that
   is `tcl-compiler-it`. It stays in the lower crate only if the record can be
   built through the lower crate's own public constructors. A lower crate
   never takes a dev-edge to a higher one: `module-layers` keeps those in the
   empty, shrink-only `dev-edges.tsv` ledger.
5. **Agreement between two owners.** A test that checks two owners agree
   lives in the lowest crate that depends normally on both. An example is
   `tcl-spectcl`'s check that `reference_body::SANDBOX_WORDS` equals
   `tcl_spec_hooks::SANDBOX_COMMANDS`.

For `struct::graph` and `struct::tree`: the subject is the registry core's
argument-role resolver (`command_prefixes::instance_method_command_prefixes_cover_struct_graph_and_tree`).
It belongs in `tcl-registry-it` (`tests/registry_argument_roles.rs`), with
dev-dependencies on the two tcllib package crates and both installed. It
keeps every positive and negative case and adds no surface-to-surface or
generic-to-surface edge. The canvas binding case, which combines Tk, tcltest
and bibtex, follows the same rule.

**Rationale.** The rules follow the role table and its allowed edges (04-dependency-hygiene,
*Crate roles* and *Rules*). They also follow rule 2 of *How generic crates
choose their test surfaces* (a test of another surface lives in the crate's
test crate), and the surface-leaf rule. Owner decisions (1)–(3) require that
registry readers leave generic crates. Choosing the owner by the assertion's
subject keeps the item 499 test public: it calls the owner's API, so
visibility is never widened. Preferring named surfaces over the catalogue
keeps a library spec edit from rebuilding an `-it` binary that does not test
that library (04-dependency-hygiene, decision 3).

**Affected tests.** Counts are keyword matches on the per-test TSVs, not
classifications.

- Registry 264 ([per-test](../split-tests-registry-264-tests.tsv)):
  - 100 rows say "cross-surface", "spans …", "both … surfaces" or "combines"
    (68 `a`, 8 `b`, 22 `b?`, 2 `?`).
  - 111 rows name a `tcl-catalogue` target (94 `a`, 4 `b`, 13 `b?`): 37
    spell it `rust/tcl-catalogue/tests`, 73 spell it `tcl-catalogue-it`, and
    1 spells it `tcl-catalogue/tests`. Rule 3
    merges the two spellings. The 8 of those rows that mention SpecTcl or
    `core_surfaces` need a rule 3 check for a `tcl-spectcl` edge.
  - 65 rows name `registry_argument_roles` paths, including the survey's
    62-test argument-role candidate.
- Compiler-side rows that say "cross-owner", "mixed owner", "mixed subject",
  "cross-crate" or "cross-surface":

  | Inventory | Rows | Inventory | Rows |
  |---|---:|---|---:|
  | diagnostics 257 | 529 | IR 252 | 21 |
  | binding 253 | 436 | native planning 256/283 | 21 |
  | compile 292 | 194 | optimiser 284 | 16 |
  | lowering 254 | 171 | 117b | 14 |
  | unit 258 | 65 | native model 117a | 12 |
  | model 249/275–277 | 50 | analysis 255 | 10 |
  | values 280 | 3 | | |

  These rows take rule 4. Rows overlapping P04–P12 keep both targets.

**Follow-up before mechanical use.**

- Give each cross-surface row its owner under rules 1–5 and its exact
  install closure (the named surfaces), verified with
  `TCL_REGISTRY_TEST_INSTALL` removed.
- Normalise the catalogue spelling in the TSVs.
- Create `tcl-registry-it` and the other `-it` harnesses with their
  `install_surfaces` helpers, and add each new crate to `crate-roles.tsv`
  (role `test`) once item 265 creates that ledger, the `deny.toml` wrappers it needs, and the nextest shard
  map.
- Reconcile with P04, P07 and P08, which have moved tests since the survey.

## 4. Private assertions

**Direction.** A private invariant that is worth keeping is preserved by the
first of these that works, tried in this order:

1. **The same contract through the owner's public API, or the oracle.**
   This includes a public identity or generation API that already exists
   because production code uses it. For example,
   `RegistrySnapshot::semantic_key()` is used by `tcl-lsp-server`,
   `tcl-cli`, `tcl-irules`, `tcl-spectcl` and `tcl-engine-tclvm-it`. Another
   example is the `HookHostEpoch` that the integration design specifies.
2. **Take the registry read out, and keep a unit test.** If the invariant
   does not depend on surface data, build the fixture with the core's public
   constructors and `tcl_registry::testing`, with no install. The test is
   then outside the 264a set (no `NOT_INSTALLED`). It may stay a
   `#[cfg(test)]` unit test in the owning crate, which AGENTS.md allows as a
   last resort for invariants with no public observation.
3. **A production check.** The options are:
   - an install-time or load-time validation that returns an error, which
     is a real contract;
   - a `debug_assert!` at the point where the invariant must hold, for
     internal consistency that only a bug can break (not for external input,
     which gets the error-returning validation above). A public test must
     reach it, and the 499 record names that test (see *Owner answers*);
   - an xtask gate, for source-shape rules.

   Each must have a production reason. None may be a test in disguise.
4. **A property or differential test through public behaviour**. For caches,
   step 14's determinism check fits: warm answers equal fresh answers, and
   randomised test order gives the same failset
   ([14-caching, *Verification*](../../../../design/compiler/crate-split/14-caching.md#verification)).

New counters, generations or accessors added only so a test can see them are
not allowed. Neither is a `trace` or `test-support` feature enabled from
dev-dependencies. That would widen visibility in effect, and it would give
the crate a second build (item 296). 14-caching deletes instrumentation
counters except as a return value behind a feature that is off in shipped
builds, and that is no test channel.

**When deletion is still right.** Owner decision (3) stands: a registry-reading
unit test in `src` is rewritten or deleted before 264's first move, with no
dev-edge exception and no widened visibility. Deletion with a 499 record is
right after options 1–4 have been tried, in these cases:

- **The mechanism is retired.** Examples: the debug install fallback
  (`integration::install_contract::with_the_variable_only_a_debug_build_installs_the_shipped_list`),
  which owner decision (1) removes; a hand-written memo that step 14 deletes
  or moves into `tcl-db` (every cache named in `ownership/memos.tsv`); and
  parity checks against an "old model" that no longer exists.
- **Performance or layout detail with no correctness consequence and no
  production reader.** Examples: `Arc` interning identity behind an equal
  `semantic_key()`; an index that warms on the second query. The public
  contract that remains is still kept by option 1 or 4. For example,
  equal stores give equal keys, unequal contents give unequal keys, and an
  answer after a write equals a fresh answer.
- **The test checks fixture bytes, not behaviour.** Example: the `c` row
  `commands::tcl::set_::tests::native_set_read_and_write_observers_match_the_selected_forms`.

The 499 record names the assertion, which of 1–4 were tried and why each
failed. "No public equivalent found yet" is not a reason. If the public
observation disagrees with the private assertion, that is not a deletion
reason: file a plan item, as items 506–515 do. If a source-scanning `c`
test is worth keeping, it becomes a gate. Example:
`relation::tests::no_registry_table_declares_a_bare_relation_slice`.

**Rationale.** AGENTS.md, *What tests test* (order of preference; private
assertions stay unit tests only as a last resort; no widened visibility; no
test bodies behind `test-support`). Owner decision (3) of item 264. Item 499
(rewrite against the owner's public API or the oracle, or delete with a
record). 14-caching (memo dispositions; instrumentation deleted). The
`module-layers` test-support-body ledger.

**Affected tests.**

- Registry 264 `?` rows (29):
  - 10 private cache and identity rows: `pack_hooks` ×4, `registry_snapshot` ×4,
    the native-registration cache, and `generations_share_the_old_caches_command_store`.
  - 6 parity or equivalence rows: four old-model or hand-rolled-rule parity
    checks, `spec_queries_reproduce_profile_queries_for_every_profile`, and
    `the_prerequisite_index_selects_what_the_full_scan_selects`.
  - The closed-evidence invariant. Its direction is an install-time check that
    no closed row overrides an authored fact, which runs per surface; that is
    option 3.
  - The install contract (retired).
  - 11 others (fixture- or oracle-backed `context`, `state_transition`,
    native numeric and iRules construction rows), which go through 1–2.
- Registry 264 `c` rows (2): one fixture-bytes deletion and one gate
  candidate.
- Registry 264 `b?` rows (92), which need equivalence checks under option 1
  or 4.
- Binding 253: 24 rows mention invalidation, including
  `an_index_is_built_on_the_second_query_and_dropped_by_a_write`,
  `original_body_index_invalidates_real_inventory_without_cloning_body_buffers`
  (`DeferredBodyIndexCache`, a memo-ledger row), and the dispatch-generation
  and representation-epoch rows. Of 1,314 binding rows, 1,217 are still `?`.

**Follow-up before mechanical use.**

- Check each `?` row against options 1–4, using the memo ledger's
  disposition for cache rows.
- Write the closed-evidence install-time check as a design note under item
  264 before its row moves.
- Run the binding rows' public property tests, and check any disagreement
  against the baseline failures first: the nine `side_effects_binding`
  failures and two identity panics are already recorded.

## 5. Work-package size

**Direction.** A coherent group below 400 tests is a package of its own.
The 400–900 range was a session-sizing target for the 264a `tcl-compiler`
library packages, which all came from one crate. It is not an ownership rule,
and no plan item or design states it. A package is coherent when all of these
hold:

- one subject-owning crate;
- at most two homes, that crate's own tests and its `-it` crate;
- one install class per home (none, named surfaces, or the shipped set);
- no row with an unselected P04–P12 overlap.

A package lands with its crate's extraction step, in the same change.
04-dependency-hygiene rule 4 requires that ("split crates inherit no
known-list row … move … in the same step"). It is never padded with other
crates' tests to reach a size.

**Values 280.** The 75-test base is one package for the `tcl-values`
extraction, and it lands with that extraction:

- 2 lattice unit tests in `tcl-values`;
- 73 `it_3::tcl_expr_eval` integration tests, from `tcl-compiler-it`.

An integration test that passes unchanged with the install removed goes to
`tcl-values`' own `tests/`, and the rest go to `tcl-values-it`. The survey's
source tracing found 52 such candidates, but none has been run that way. The four extra candidates join only
after they are verified:

- 3 `native_arithmetic_conformance` tests, which need a C Tcl reference
  interpreter; Jim is optional;
- the `core_analyses` formatter test, which needs its installer removal
  verified.

The package does not combine with model 249/275–277, IR 252 or the 100 P12
overlap rows, because each of those has a different owner or an unselected
target. Of the 191 counted rows (106 `a`, 81 `b`, 4 `b?`), 12 client-subject
tests stay with their owners. The seven SCCP references are not counted.

**Other small groups in the survey** keep their own packages under the same
test:

| Group | Tests | Note |
|---|---:|---|
| native model 117a | 32 | 12 unit and 20 `tcl-native-model-it` |
| lowering 254 | 65 | 34 `-it` and 31 unit |
| IR 252 registry-free unit candidates | 24 | |
| registry argument roles | 62 | |
| Tcl clause grammar | 16 | |
| binding public source group | 22 | |
| model unit candidates | 24 | |
| F5 explain private-helper candidates | 3 | |

Each still needs its own verification before it is mechanical.

**Rationale.** Owner decisions (1)–(3) and item 499 fix where tests go and how
they are rewritten; none fixes a size. A size floor would push unrelated
tests into one harness, and that breaks rule 1 of decision 3 and the
known-list rule. The 264a packages were sized for sessions over one crate's
8,620 library tests ([registry-test-moves-compiler.tsv](../registry-test-moves-compiler.tsv)).
The split's crates are smaller.

**Follow-up before mechanical use.**

- For values:
  - run the 73 tests with `TCL_REGISTRY_TEST_INSTALL` removed, to split
    them between `tests/` and `-it`;
  - provide C Tcl reference interpreters, to verify the oracle candidate;
  - verify the formatter fixture after the split;
  - leave the 100 P12 rows until P12 resumes.
- For every group: an exact install closure, a fixture check and an export
  check.
- Reconcile with tests other sessions have moved since `ecf981ee` (P04, P07
  and P08 are marked done in `registry-test-moves-compiler.tsv`).
- Investigate the recorded baseline failures before calling any move
  behaviour-preserving.

## Design and plan changes made with these decisions

Each is a short dated note, and no item's status changes:

- [117-native-model](../../../../design/registry/registry-split/117-native-model.md):
  - the vocabulary test is widened to anything per-command semantics or spec
    statics call (decision 1);
  - open question 3 is settled (above the core);
  - `reference_body` is classed as core vocabulary, and its registry reads
    are taken from the caller (decision 2).
- [04-dependency-hygiene](../../../../design/registry/registry-split/04-dependency-hygiene.md):
  - test homes are chosen by the assertion's subject (decision 3);
  - named surfaces are preferred over the catalogue;
  - shipped-set tests live in `tcl-catalogue`'s own `tests/`.
- [plan.md](../../plan.md):
  - item 117 (117b), the same refinement as the design note;
  - item 499, the order of attempts before a private assertion is deleted
    (decision 4).

## Owner answers (1 December 2026)

These were open for the owner. They are now settled as follows.

- **Compiled environments are not a registry read.** A *registry read* is
  anything that needs an install: it panics with `NOT_INSTALLED` when nothing
  is installed. The language environments and lexer grammar
  (`EnvironmentRegistry`, `LexerConfig::for_dialect`,
  `DialectPoint::of_dialect_name`) stay compiled-in foundation data in
  `tcl-dialect`. Every layer reads them, the lexer included, so making them
  installable would push an install requirement into the lowest crates.
  Item 307 moves library command surfaces into images, not the language
  environments. A note on item 307 says so.
  - Effect: `expression_references_use_the_original_lexer_grammar` and the
    TclOO grammar rows in P2 that read the compiled environment are outside
    264a and stay where they are, as owning-crate tests.
  - If environments ever become installable, the survey picks those tests up
    by their `NOT_INSTALLED` panics, so nothing needs deciding ahead of time.
- **`ConstOps` stays in the registry core; it does not move to
  `tcl-cmd-core`.** D-G moves `ExactValue` (with `Interval`) down so that
  `CommandSemantics` can speak values, and that is enough vocabulary.
  `ConstOps` is analysis machinery: its closure brings `AnalysisContext`,
  `Budget` and the decline reasons. Moving it into a crate the runtime and VM
  link would work against the layering the split enforces, and nothing below
  the core folds today.
  - It is recorded as *not planned*. Revisit it only if a runtime or VM fold
    path needs the same semantics. Then write a design first, probably
    splitting a pure evaluation trait (`tcl-cmd-core`) from the analysis
    wrapper (core).
  - Decision 1 is unaffected.
- **Debug assertions are allowed, chosen by where the invariant can break.**
  - **Error-returning validation** for anything that comes from outside the
    code: installed surfaces, packs, specs, user command definitions and
    overlays. Release builds must not silently accept bad input, so it is
    rejected with an error the public API reports, and that error is tested
    publicly.
  - **`debug_assert!`** for internal consistency that only a bug can break.
    Examples: a cache hit returning the identity it was stored under, a
    generation number that only grows, an invalidation firing before the next
    read.
  - **Condition:** a `debug_assert!` that replaces a deleted test must be
    reached by a public test (fresh-versus-warm, or edit-then-reread), and
    that test is named in the test's 499 record. Otherwise the assert never
    runs and the coverage is lost silently.
  - This refines step 3 of decision 4.
