# r4-existence review

Base `origin/rust` c15ee09e0. Read-only review: nothing built or run apart from small tclsh checks. Line numbers are in each PR's head.

## 2827: unset inside an existence guard ends the guard (#2371). MERGE-AFTER-FIX (minor)
The fix is correct and sits in the right owner. All three guard exemptions now yield when the rung holds the place `Unbound`: the statement read, the guarded `return`, and the phi incoming from a guarded predecessor. MayBound keeps the exemption.
- nit, helpers.rs:528: the opaque-`switch` may-def loop still exempts on `ctx.sccp.guarded(..)` without the new Unbound check. `if {[info exists x]} {unset x; switch … {…}}`, where an arm may write `x`, keeps the old blind spot. This is consistent in effect, because the walk takes the prior version, but it is a fourth copy of the exemption that the PR does not mention.
- nit: the three sites each query the rung a different way. dataflow.rs:1736 uses `reportable_link_or_place`, dataflow.rs:2252 uses `reportable(place_fact(..))`, and helpers.rs:503 uses raw `ctx.sccp.existence_at_exit`, which skips `FunctionUnit::existence`'s tier gate. There is no behaviour difference today, because existence is only computed in the Deep tier. 2863 already threads `fu` into `build_phi_undef_index`, so the helper could use `fu.existence(symbol, ExistencePoint::Exit(pred))`.
- Tests: CLI and e2e, red-first. OK.

## 2845: a literal element no write made reads as unset (#2374). MERGE-AFTER-FIX
The fix reuses the rung's per-element fact through the same `reportable_link_or_place(..) == Unbound` query as 2827, which is good. The extra skips (`may_define_at` for fans, and statements that substitute a command) are conservative.
- should-fix, dataflow.rs:3422-3425: inserting `struct ArrayDefaults` split the doc comment of `arrays_with_possible_defaults`. "Arrays whose absent elements may have a fallback…" now documents the struct, and the function has no doc.
- should-fix (cohesion with 2879): `ArrayDefaults::literal_element` (dataflow.rs:3454) defines a literal key as "index has no `$ [ \`" and does not check the base. 2879 adds `ir_helpers::computed_key_array` (key has `$` or `[`, base has none of `$ [ \`). Base already has `existence_query::computed_element_base`, which accepts a bareword base only, so neither `::env($k)` nor `ns::a($k)`. That makes three classifiers of one fact, and they disagree on `\` keys and qualified bases. Consolidate into one key-kind helper (literal, computed, or unknown).
- nit: `substitutes_a_command` re-lexes the statement slice on every candidate read. This is acceptable because it only runs on the element-point path. It is a syntactic stand-in for "the place fact before the statement ignores the statement's own word effects", so a `[clock seconds]` beside `$a(j)` also silences the read (a false negative only).
- Integration risk (not verified): with 2879 a bare-statement `info exists a($k)`, and with 2841 a one-word `set a(j)`, add new element-fan and element reads on the `element_point` path. The `reads_only_array_base` and existence-query skips should cover them. Add `proc p {k} {set a(x) 1; info exists a($k); set a(j)}` (W210 only on `set a(j)`) to the integration run.

## 2863: kill the variable of a loop over an empty list (#2441). MERGE
`build_phi_undef_index` records any statement definition that the rung holds `Unbound` at its own version as killed. This reads an existing fact and adds no new prover. It also follows the lattice for the "set before the loop" control: an empty loop Preserves, so the version is Unbound only when the prior was. tclsh 8.4, 8.6 and 9.0 confirm `foreach {x y} {} {}; puts $y` raises and `set x 1; foreach x {} {}; puts $x` prints 1.
- Conflict with 2871 in helpers.rs (`build_phi_undef_index(fu, …)` against 2871's added `let unseen_call_sites = …` on the adjacent line) and in the `value-transfers.md` W210 bullet. Both are trivial to resolve.

## 2871: a merge after unseen code reads as possibly set (#2335). MERGE
The version-0 phi operand is skipped when an unseen-call site is in the predecessor block or dominates it. It uses the same site list and predicate as the statement-read suppression, and `unseen_call_before` (helpers.rs:1035) is extracted cleanly. This consistently extends W210's existing unseen-code policy: never-assigned names only, and inside a procedure only a sourced file counts.
- nit (cohesion with 2881): 2881 adds `StoreObservers::unseen_code_ran_before` (elimination.rs:1262), a "may" (reachability) form of the same question, while this PR's is a "must" (dominance) form. Both are right for their direction. Co-locate them with `ir_helpers::frame_unseen_call_sites` and name the quantifier, so a later edit does not swap them.

## 2885: a computed upvar target silences a return read (#2576). MERGE
One condition, `binding_version == 0 || fu.dynamic_names.writes` (dataflow.rs:2202), lines up the `return` emitter with the statement emitter's existing early return (dataflow.rs:1403). The a3 trade-off is documented. Only test-file conflicts with 2845 and 2871.

## 2832: docs say only `info exists` / `array exists` narrow (#2372). MERGE
Docs only. The note now matches `sccp-core-analyses.md`. It stays consistent with 2879, where a computed-key `info exists` is still `info exists`. Possible textual conflict with 2827's hunk in the same KCS section (adjacent lines); resolve at merge time.

## 2873: per-item walk resolves imported heads (#2286). MERGE
`per_item_setup` now sets `head_identities` the way `analyse` does, and the iRules event scan reuses it. There is a parity test in per_item plus a release report test over both walks and an e2e test.
- Not verified: isolated proc-body passes still run with an empty `head_identities` and do not key on it. This is fine as long as the tcltest W210 runs only on the shell's diagnostic tail, which the tests suggest. Not checked for `test` inside a proc body.

## 2881: keep a store that an unseen-code write trace may observe (#2142). MERGE-AFTER-FIX
The site list moves to `ir_helpers::frame_unseen_call_sites` and is shared by W210 and O109/O126/coupling, which is a good single owner. Reachability over at least one edge correctly covers loops.
- should-fix (soundness direction), elimination.rs:1242: the observer uses W210's precision policy, under which a procedure only counts a sourced file, as the soundness predicate for a rewrite. Inside a procedure, any unseen command can `uplevel 1 {trace add variable f write …}`. The SSA already models this: `ssa::is_observed_by_unseen_call` records locals at every unseen call in a procedure, and the rung clobbers them to MayBound. So `proc p {} { foo; set f 0; set f 1 }`, with `foo` in another file adding the trace, still loses `set f 0` to O109. tclsh 8.6 with that `foo` prints `trace 0`, `trace 1`. Either count every unseen call for the trace observer (which costs precision) or document it as a deliberate limit in the O109/O126 KCS notes. Right now the notes say only "a file a procedure sources".
- nit: `StoreObservers::of` walks all CFG blocks, while W210 walks only the `considered` ones. This is conservative and fine.

## 2879: a computed-key name-role read reads the whole array (#2268). MERGE-AFTER-FIX
The fix lands in the shared producers (the var_refs name-role scan and the read projection's `unnamed_argument_indices`). Follow-up 6d853fe94 handles the W210 existence-query regression.
- should-fix, ir_helpers.rs:1086: `computed_key_array` duplicates `existence_query::computed_element_base` (existence_query.rs:71, used by tcl_expr_eval and value_transfer). It also differs from it: `computed_key_array` accepts `::env($k)` and `ns::a($k)`, which the existing helper rejects on purpose ("`::env($k)` may be populated outside the function's view"). Reuse or extend the existing helper, and share it with 2845's literal-key test.
- Gap shared with 2841 (not verified, no binary): the statement-level one-word getter under a computed key, `proc s {k} {set a(x) 1; set a($k)}` (tclsh returns 1), is covered by neither PR. 2841 sends only a static-literal name to the generic lowering. `lower_set`'s `make_call` records no read. `names_a_dynamic_variable("a($k)")` is false, so no dynamic-read barrier silences W211/O126. The result is probably W211 on `a(x)`, and O126 may drop it. Check on the integration branch.

## 2887: upvar / namespace upvar otherVar gets ArgRole::VarCell (#2259). MERGE-AFTER-FIX (minor)
The role is well scoped: `names_variable()` is false, so SSA/W210/W211 are unchanged. Consumers are semantic tokens, the rename hazard, minimize, `var_scoping` pairing, and the analyser's `dynamic_variable_names` (writes:false). The per-item graft fix for `dynamic_variable_names` is a real parity bug fix.
- Cohesion: the compiler's own frame-effect owners do not read `VarCell`. `cfg_builder/upvar_info.rs::record_upvar_call` still pairs `rest[i], rest[i+1]` from `FrameArgLayout::AliasPairs`, and `dynamic_names.rs` treats AliasPairs as nothing. So there are two encodings of the same pairing: the registry repeated-args layout and FrameEffectSpec. None of the other PRs in this set consume `VarCell`. 2885 uses `fu.dynamic_names.writes`, fed by upvar_info's `has_unresolvable_caller_target`, so there is no inconsistency today. A same-frame `upvar 0 $n x; set x 1` still raises no dynamic write in either owner (pre-existing, not verified end to end). Follow-up: let upvar_info and dynamic_names read `VarCell`.
- nit, var_scoping.rs:49: the touched `registry_role_indices` keeps `if command == "namespace upvar"`, a command-name match in a consumer (pre-existing, but this PR reworks the function).
- Note (tclsh): `upvar 0 a` is wrong # args on 8.4 but accepted on 8.6/9.0 (parity picks the level). The registry's parity layout matches 8.6+. Only error shapes differ, and this predates the PR.

## 2841: a one-word `set` reads its variable (#2264). MERGE-AFTER-FIX (minor)
The hook declines a static one-word `set`, so the generic lowering carries the registry's `VarRead`. That is correct and owner-based, and O126 is safe for the repro.
- should-fix: the computed-key getter `set a($k)` stays on `make_call` with no read (see 2879 above). Either let it fall through as well (`a($k)` is not a dynamic name) or record why it is excluded. Dropping the precision-limitations entry is fine for the literal case.

## Cohesion
- **Existence lattice.** 2827, 2845 and 2863 all key on the rung's `Unbound` (not MayBound). A guard's word yields only to Unbound (2827). A literal element is reported only at Unbound (2845). An Unbound-at-definition version is a kill (2863). These are consistent: MayBound stays "exempt under a guard, reportable outside it", as on base. They use four rung accessors: `reportable_link_or_place`, `reportable(place_fact)`, raw `sccp.existence_at_exit`, and `fu.existence(Version)`. Consolidate on `FunctionUnit::existence`.
- **Unseen code.** 2871 (W210, may-have-set, suppresses) and 2881 (O109/O126, may-observe, keeps) now share `frame_unseen_call_sites` once 2881 lands, and agree on the site list. Both inherit W210's "in a procedure, only a sourced file" policy. That is safe for a warning that stays quiet, but it is narrower than the SSA and rung model (every unseen call reaches locals) and unsafe for 2881's rewrite. The two "unseen before" predicates (dominance in 2871, reachability in 2881) are both correct but live in different modules.
- **Array keys.** There are three classifiers for literal versus computed element keys: 2845 `literal_element`, 2879 `computed_key_array`, and base `computed_element_base`. They disagree on qualified bases and backslashes. Unify them.
- **VarCell (2887).** The registry, rename, tokens and minimize consume it. The compiler dataflow (`upvar_info`, `dynamic_names`) and the other PRs here do not, so nothing contradicts it. It is just not yet the single source of truth for upvar pairing.
- **Getter reads.** Neither 2841 nor 2879 covers the statement-level `set a($k)` getter.

## Order
- No hard dependencies. Merge conflicts (git merge-tree), all trivial: 2863×2871 (helpers.rs `build_phi_undef_index` call site and value-transfers.md); 2827×2879, 2845×2871, 2845×2885, 2871×2885 (appends to `value_transfers_cli.rs`). The KCS W210 note is touched by 2827, 2832, 2845, 2863 and 2871. Expect adjacent hunks.
- Suggested order: 2832 → 2827 → 2863 → 2871 (rebased on 2863's `fu` signature) → 2881 (it moves `collect_unseen_call_sites`, which 2871 still calls; the call remains valid through the wrapper) → 2845 → 2879 (then unify the key helpers with 2845) → 2841 → 2885 → 2887 → 2873.

## Structural commonalities
2884 and 2864 are outside this set. I only read their titles and file stats; everything else below I checked in this set's code.

1. **"Code the module cannot see" (UnseenEffects).** Each PR asks the question separately:
   - 2871: `helpers::unseen_call_before`, a dominance or "must" form. It skips a version-0 phi operand.
   - 2881: `ir_helpers::frame_unseen_call_sites` plus `StoreObservers::{of, unseen_code_ran_before}`, a reachability or "may" form. It keeps stores.
   - 2885: `fu.dynamic_names.writes`, which `upvar_info::has_unresolvable_caller_target` feeds, used inside `return_read_fires_w210`.
   - 2864: `command_binding` computed head (title only). 2884: host-view seeding (title only).
   - Base already holds three related facts: `ssa::unseen_call_versions` / `value_clobbers` (any unseen call reaches locals), `sccp::clobber_at_unseen_call` (rung sets MayBound), and W210's own `UndefSuppression::unseen_call_sites` (in a procedure, only a sourced file counts).

   These policies disagree inside a procedure. That disagreement is what makes 2881 unsound for `foo` with `uplevel 1 trace add`.

   Owner: one `UnseenEffects` fact on `FunctionUnit`, computed once in `compilation_unit` from the CFG builder's `UnseenCall` markers and the `DynamicNameBarrier`. It would hold the sites and their kind (sourced file, unseen command, computed head, caller-frame computed target), what each may do (`may_write_locals`, `may_trace`, `may_read`), and `ran_before_must(block, idx)` / `ran_before_may(block, idx)`. Consumers pick a policy explicitly: W210 picks the lenient one, rewrites pick the sound one.

   Timing: follow-up. Before merging 2881, either make its trace observer count every unseen call in a procedure, or document the limit.

2. **Existence kill and keep rules added one at a time.**
   - 2827: three guard-exemption sites (dataflow.rs `record_chain_w210_uses`, `return_read_fires_w210`, helpers.rs `PhiUndefIndex::build`) each get an "unless Unbound" check. The fourth site, the may-defs loop, does not.
   - 2863: an `Unbound` definition counts as killed in `build_phi_undef_index`.
   - 2871: a version-0 operand after unseen code is skipped in `PhiUndefIndex::build`.
   - 2845: an `element_point` gate in `record_chain_w210_uses`.
   - 2885: a `dynamic_names` early-out in `return_read_fires_w210`.
   - They query the rung four ways: `reportable_link_or_place`, `reportable(place_fact)`, raw `sccp.existence_at_exit`, and `fu.existence(Version)`.

   Owner: one `W210ReadVerdict` / `read_is_unbound(fu, site, var) -> Option<Existence>` in `analyser/diagnostics`. It would apply the guard, link, element, unseen and dynamic rules in one order over `FunctionUnit::existence`, and the statement, return and phi-incoming paths would all call it. In the longer term the phi undef walk should become a reader of the rung's `existence_exits` rather than a parallel lattice.

   Timing: follow-up. Before merge, the only step needed is the 2863 and 2871 rebase.

3. **Array-element observation and key classification.**
   - 2879: `ir_helpers::computed_key_array`, plus `VariableReadProjection::unnamed_argument_indices` and a reworked var_refs `ScannedWord`.
   - 2845: `ArrayDefaults::literal_element`, `may_define_at`.
   - Base: `existence_query::computed_element_base` and `dynamic_names::names_a_dynamic_variable`, which treats `a($k)` as not dynamic.
   - 2841: the one-word getter excludes the computed key.

   The helpers disagree on qualified bases, `\`, and the getter `set a($k)`.

   Owner: an `ElementKey { Literal, Computed, NotElement }` classifier in `tcl-syntax::naming` (beside `split_element_ref`), used by all of the above.

   Timing: before merge for 2879 (reuse rather than add a third helper). The rest is a follow-up.

4. **Upvar pairing.** 2887 adds `ArgRole::VarCell`, which is used for `var_scoping` pairing, rename, tokens and minimize. Meanwhile `upvar_info::record_upvar_call` and `dynamic_names::scan_frame_effect` (`AliasPairs`) still pair words by position, and 2885 depends on that.

   Owner: derive AliasPairs pairing from the registry's `VarCell`/`VarWrite` layout, so a single layout drives everything.

   Timing: follow-up.
