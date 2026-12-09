# r7-value-diags review

Base `origin/rust` c15ee09e0. Every PR is based on c15ee09e0 except 2836 and 2889, which are 23 commits behind (merge-base a44291bb2).
Nothing was built or run except tclsh probes. Every finding below comes from reading the code unless it is marked "unverified".

## 2824 — W240–W242: proven loop bound and step (#2452) — MERGE
The loop bound and step can now each be a literal or a lone `$name` (`PlanInteger`). A `$name` is resolved only when `LoopWrites::none()` holds, through the same `loop_start_integer` (`sccp.value_at(node.start, …)`) that reads the counter's start. A `$s` step is accepted only when the registry's cell-update route, run with 7 and -3 in its place, stores each value. The condition yields both readings for `$i < $n`, and the step decides which variable is the counter.
- nit, bounds_checks.rs:321 `never_terminates`: a variable bound is a solver `ConstValue::Int`. With `eq`/`ne` (string comparison) and a non-canonical spelling, the check can only lose a warning, never invent one. Fine as is.
- Tests: CLI test on every release plus a tclsh-guarded run, and unit tests for `plan_increment` and `parse_simple_for_cond`, including the parameter and written-in-loop negatives. They would fail before the change.

## 2854 — W240: rotated `for`'s false test is one pass (#2384) — MERGE
`header_fact` checks `cfg.condition_owners[span].true_at_entry` on a false Applied branch and returns the new `HeaderFact::Once`. `resolve` treats `Once` like `Always`: no W240 and no W242. This is a small change in the right owner, the existing `ConditionOwner` fact. The CLI test runs tclsh on every release, with break, continue, uplevel and foreach variants.

## 2868 — W230/W232: loop exit index in a quoted word; slice past the end (#2387) — MERGE (or land via 2883, which contains it)
- `proven_substitution` now reads `fu.sccp.value_at(block, key)` instead of `sccp.values`. This is the same block-qualified primitive 2824 uses. It also changes what hover and inlay hints show, which is intended.
- `pair_slice_empty` becomes `first.max(0) > last.min(len-1)`, which is correct for Tcl. I checked tclsh 8.4–9.1: `lrange {a b c} 3 end` is empty and `string replace abc 3 end X` returns `abc`.
- The rule is shared with `lreplace`. `lreplace {a b c} 3 end X` raises on 8.4/8.5 and appends on 8.6+ (verified), but the `lo_index >= length` path already sent that case to the release-aware `list_replace_past_end` message, so behaviour does not change there.

## 2883 — W230/W232: container written as a command substitution (#2438) — MERGE (should-fix follow-up)
Own delta over 2868: `SubstitutionRoutes` runs a whole-word `[cmd]` on its declared route, under `FoldTrust::ObservedBindings`, with no procedure runs and no `const_fold`. `may_be_proven` now keeps whole-word `Cmd` tokens.
- should-fix (design), value_transfer.rs:2572 `LatticeDriver::trusted`: the "a document-declared stub is not the builtin" rule is added only when a driver carries `surface` (only `SubstitutionRoutes` does). The per-unit lattice still folds a stubbed builtin, so the two disagree. The PR's own validation shows `set l [split …]; lindex $l 9` still draws W230 under `stub split` while `lindex [split …] 9` does not. The check belongs in the shared lattice's trust, not in one consumer's driver. File a follow-up at minimum.
- nit: `SubstitutionRoutes::evaluate` (value_transfer.rs:5131) rebuilds "uses minus `written`" by hand. 2865's `template_plans_in` (value_transfer.rs:2307 on 2865) builds the same map. One helper would serve both.

## 2877 — W230: value routes for lrange/lreverse/lrepeat/concat/join (#2437) — MERGE
The routes are registry-declared (`NativeEvalId`, SpecTcl catalogue, `PACK_DIRECT_EVALUATORS`), with release-aware index and count reading and budget charged before building.
- I checked the concat trim against tclsh 8.4–9.1: `concat a {b\\   } c` gives `a b\\  c` on every release.
- I checked the `#` claim: `concat [list foo] [list #]` gives `foo #` on 8.4/8.5 and `foo {#}` on 8.6+. The 8.5 decline is correct.
- The VM `concat` change follows the shared core and has a test.
- No issues found. Textual conflicts with 2883 in the W230 KCS page and `value-transfers-migration.md`.

## 2865 — W102: proven `subst` switch in a command substitution (#2451) — MERGE
`template_plans_in` now also covers lifted calls in statement words (reusing `written_before`) and in `return` values and conditions (read at `exit_versions`). One `template_plan` helper replaces the inlined code. `settled_statements` keeps a plan only when every block that evaluates the span agrees.
- nit, value_transfer.rs:2316 (on 2865): terminator calls are lifted with `DocumentCommandSurface::new(self.registry, None)`, which ignores document stubs. 2883 reads the real document surface. Neither is wrong for W102, since it only narrows, but the two now read lifted calls under different surfaces.
- Tests: unit test on `SccpResult::template_plans` plus an analyser test. The CLI test conflicts textually in `cli.rs` with 2812 and 2858.

## 2812 — T100/W103: shared pipe-free `open` path proof (#2555) — MERGE
`value_shapes::pipe_free_channel_path` is now the single proof for both W103 and T100. `tcl_registry::taint::opens_command_pipeline` is the single registry gate, and W103's old `security_spec` did the same `registry.get`. The T100 side resolves nested heads (`NestedHeads`) so that a shadowing `proc file` keeps T100, and there is a test for that.
- I checked that colour-based `normalised_var` cannot be fooled through concatenation or `file join`: `interpolation_carve_out` clears `PATH_NORMALISED`, and an unclassified substitution applies `shape_unproven`.
- Tests cover 8.4 (where T100 is kept), raw paths, a tainted `file join` tail, and both shadowing forms.

## 2847 — T100: read solved taints with the unit that solved them (#2243) — MERGE
The memo now stores finished checks (`CheckSolve::checks`), never the raw symbol-keyed solve. The old API is split into `push_taint_checks` and `push_module_checks`. IRULE3103 moves into `push_module_checks` behind the same `is_irules_dialect` gate. No stale callers remain (grep is clean). The lsp-db test and the e2e test both reproduce the bug.

## 2858 — T100: join receiver classes over every eager run (#2427) — MERGE
`EagerInvocations` now keeps a `BTreeSet` of run positions, and `named()` still returns the first. `instance_classes_before` computes every horizon in one pass, and states are unioned per procedure. All consumers of `unique_instance_class` are may-facts (taint sources, instance-option SSA defs, callback inputs), so taking the union does not suppress anything. A receiver seen as two different classes still abstains.

## 2836 — W105 inside `[…]` — CLOSE-SUPERSEDED by 2889
2889 contains all four of 2836's commits and then removes 2836's hook skip list in favour of one owner. Landing 2836 first only creates an intermediate state that 2889 rewrites. Merging 2889 alone ends at the same tree as 2836 followed by 2889.

## 2889 — W105: one owner for every script argument — MERGE-AFTER-FIX
`emit_w105_at_body_roles` (commands.rs:4400) emits W105 at the surface's `ArgRole::Body` indices for the resolved head, keeps the namespace-import fallback, and checks only the first word of a concatenating script. It runs from `process_command` before hook dispatch and from the `[…]` walker. The generic-walk W105 calls are removed. The brace fix is withheld for a substituting non-`Plain` body: `plain_body_arg_indices` already exists on rust, and `tcl_syntax::list::brace_quotable` reuses `scan_element`. The design is right.
- should-fix (process): the branch is 23 commits behind rust. Its serde lockfile commit f7829366e is a no-op against rust, which already has serde 1.0.230 with identical lockfiles. It needs a rust merge and a regenerated `docs/generated/value-transfers.md`.
- nit, commands.rs:4444: `same_frame` reads `registry.plain_body_arg_indices` (registry only) while the body indices come from `command_surface` (stubs included). A stubbed body command therefore never gets the fix, which errs on the safe side.
- nit: the old per-body loop skipped bodies when `!valid_irules_event`. The new owner emits W105 for an invalid `when` event too.
- unverified: `analyse_list_quoted_body` (presubstituted `process_command`) now gets W105 for hook-family bodies of list-built commands (`eval [list foreach …]`). The span comes from the synthetic token. Check one example on the integration branch.

## 2844 — W140 decided after the whole file (#2289) — MERGE (should-fix)
A new post-walk pass, `interp_existence.rs`:
- an eval inside a body counts any creation;
- a load-time eval counts a body creation only when that body may run earlier (`CallGraph.earliest`) or the procedure's name appears beyond its calls and declarations.
A body that creates an interpreter still forces the per-item fallback, so `possible_interp_creates` is complete. Pending sites and `dynamic_interp_ops` are grafted through the per-item path.
- should-fix (design), interp_existence.rs:127 and 198: `proc_named_beyond_its_calls` counts raw word occurrences of the procedure's tail in `self.source`, including comments, strings, variables, and other namespaces' procedures with the same tail. It only errs toward suppressing W140, but it is a lexical side scan beside the analyser's own reference facts (`command_invocations`, callback and command-prefix roles). Prefer the recorded command-name references.
- nit: a call written in a deferred callback at load time (`after 0 New`) resolves and becomes a root at its offset, so it counts as running before a later eval. This also errs toward suppression.
- unverified: a body `rename` that creates an interpreter (handlers.rs about line 5553) adds to `created_interp_keys` but not to `possible_interp_creates`, so it does not force the per-item fallback. Per-item and whole-file runs could then differ for an in-body eval of that name.

## Cohesion
- **Loop facts (2824 / 2854 / 2868)**: they read the same owners and do not contradict each other.
  - 2854 reads `sccp.constant_branches` plus `cfg.condition_owners.true_at_entry`.
  - 2824 runs only when no header fact exists (`header_fact` is None, then `settle`). It reads `sccp.value_at(loop start block, exit_versions)` and `LoopWrites`.
  - 2868 reads `sccp.value_at(word's block, use version)`.
  - When a rotated `for` is false after its step, 2854 returns `Once` before 2824's `settle` is ever consulted, so no W241 can be drawn for a loop that terminates.
  - All three use `value_at` and branch facts, with no parallel loop model.
- **value_transfer.rs (2865, 2868, 2883)**: no textual conflicts. 2865 and 2883 each build "a command substitution's uses minus `written_before`" by hand and read lifted calls under different surfaces (registry only vs the document surface). A shared helper would be better (nit).
- **2883 vs the shared lattice**: the stub-trust rule should move into `LatticeDriver::trusted` for every driver (see 2883).
- **2877 and 2883 complement each other**: once both land, `lindex [lrange …] 9` is read. No code dependency.
- **release_diagnostic_reports.rs (2812, 2844, 2889)**: tests are appended and the files merge cleanly.
- **commands.rs and per_item.rs (2844, 2889)**: edits are disjoint and merge cleanly.
- **Textual conflicts (from `git merge-tree`)**:
  - `docs/generated/value-transfers.md`: 2824 with 2854, 2868 and 2883; 2854 with 2868 and 2883. Regenerate after merging.
  - `value_transfers_cli.rs`: 2824 with 2854.
  - `value-transfers-migration.md`: 2824 with 2865; 2877 with 2883.
  - W230 KCS page: 2877 with 2883.
  - `pass-fact-ownership-matrix.md`: 2865 with 2883.
  - `rust/tcl-cli/tests/cli.rs`: 2812 with 2858 and 2865; 2858 with 2865.
  - All are adjacent appends. None is semantic.

## Order
1. Independent, any order: 2847, 2858, 2812, 2844.
2. Loop and index work: 2824, then 2854 (resolve the CLI test append), then 2877, then 2883, which brings 2868 with it. 2868 can merge first instead; the tree is the same. 2865 can go anywhere after 2824 (doc conflicts only).
3. W105: 2889 alone after a rust merge, and close 2836. If 2836 is kept, it must land before 2889, but it adds nothing.
4. Regenerate `docs/generated/value-transfers.md` once on the integration branch.

## Structural commonalities
1. **Load-time "may this procedure have run before offset X"**. This is the strongest duplication in the set.
   - 2844: `interp_existence.rs` `CallGraph::of` / `earliest`, plus `reached_unseen` / `proc_named_beyond_its_calls`, which scans the source text for the name.
   - 2858: `interprocedural/eager.rs` `EagerInvocations`. `named()` / `runs()` answer the same question, and `unnamed_from` covers computed heads, callbacks and sourced files from registry roles.
   - The two disagree on detail. EagerInvocations treats a stored callback (`after 0 New`) as running after the load; 2844 counts it as a root at its offset. For unseen calls, EagerInvocations uses `unnamed_from`; 2844 counts words in the text.
   - Owner: `crate::interprocedural::eager::EagerInvocations`, exposed to the analyser (or W140 moved to a pass that has the unit).
   - When: should-fix for 2844, preferably before merge. At minimum, open a follow-up issue that drops `word_occurrences`.
2. **Reading a command substitution at its host: lifted call, then "uses minus `written_before`", then the block's lattice values**.
   - 2865: `LatticeDriver::template_plans_in` / `lifted_template_plan`, with the filter map at value_transfer.rs:2307.
   - 2883: `SubstitutionRoutes::evaluate` (value_transfer.rs:5131).
   - Existing code: `proven_substituted_word_value`.
   - 2868 makes the block-qualified read (`value_at(block, …)`) the rule for proven words. 2865's terminator path reads `values` at `exit_versions` instead.
   - Owner: one `value_transfer::SubstitutionReading { block, uses }` constructor, from a `SubstitutionHost` plus a call index, that every consumer uses.
   - When: follow-up, after 2865 and 2883 land.
3. **Who a nested head really is (shadowing, rebinding, document stubs)**.
   - 2812: `taint.rs` `NestedHeads::resolve`, using the shadowed-builtins closure and `CommandBindingRealm`.
   - 2883: `LatticeDriver::trusted` plus the new `surface.declares`.
   - 2865: lifts terminator calls under `DocumentCommandSurface::new(registry, None)`, so stubs are ignored.
   - 2889: `head_identities.head_words` plus `command_surface`, but `plain_body_arg_indices` is registry only.
   - Four views of the same question.
   - Owner: one resolver in `crate::realm` that combines `CommandBindingRealm`, `DocumentCommandSurface` and shadowed builtins, consumed by the taint scan, the lattice driver and the analyser.
   - When: follow-up. Before merge, at least make 2883's stub rule apply to every `LatticeDriver`, not only `SubstitutionRoutes`.
4. **Loop facts (2824, 2854, 2868)**.
   - Already on shared primitives: `dataflow.rs` `header_fact` (2854's `Once`) and `loop_start_integer` / `loop_writes` (2824), plus `sccp.value_at` (2868).
   - 2824's `PlanInteger::resolve` and 2868's exit read are the same "integer at block B" question asked from two sites.
   - Owner: a `LoopFacts` view per `cfg::LoopNode` in `analyser/diagnostics/dataflow.rs`, holding the header decision (Never/Once/Always), integer-at-start and writes. `bounds_checks.rs` would consume only that view.
   - When: follow-up. No contradiction blocks merge.
5. **Container provenance for W230/W232**.
   - 2877 declares registry routes for list builders. 2883 evaluates in-call substitutions through those same routes.
   - This is already one mechanism (the declared route). Do not add per-command container code.
   - Nothing to do. Land 2877 before 2883 so the substitution path gains the builders.
6. **Per-command role-position checks emitted once per written command**.
   - 2889's `emit_w105_at_body_roles` is called from `process_command` and from `dispatch_nested_segment`, next to `dispatch_expr_arguments`, which has the same shape.
   - Owner: one "role-site checks" entry in `analyser/commands.rs` that both walkers call, covering expression, body and future roles.
   - When: follow-up. 2889 is already the single W105 owner.
7. **Queue a site during the walk, decide after the walk, carry it through the per-item graft**.
   - 2844 adds `pending_w140`, `flush_w140_diagnostics` and `BodyFragment.w140` / `dynamic_interp_ops`.
   - The same pattern already exists for `pending_w304`, `loop_candidates` (2824, 2854) and `pending_var_literal_checks`. Each adds its own field, shift and flush.
   - Owner: a generic deferred-site queue in `analyser/state.rs` with one graft shift.
   - When: follow-up.
8. **Path-shape proofs**. 2812's `value_shapes::pipe_free_channel_path`, parameterised by transform and normalised-variable closures, is already the right single-owner shape for W103 and T100. Nothing to do.
