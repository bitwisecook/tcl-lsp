# r5-ssa-binding review

Base origin/rust c15ee09e0. Read-only review: no cargo build, so end-to-end rewrite claims are marked as verified by reading the code or by tclsh only.

## 2852: root-frame spellings as aliases (#2305, #2370). MERGE
Adds `cfg::Function::root_frame`, set only on the top-level Script CFG whose namespace is `::`. Adds `SsaFunction::root_frame_peers`: relative names, plus their array bases, that the same body also spells absolutely, compared through `normalise_qualified_name`, so `tcl::go` vs `::tcl::go` is also covered. Every escaping set (SCCP, propagation, chain_fold, sharing, type_infer) abstains on them, as do `store_is_seen_elsewhere`, `store_observed_outside_ssa` and W210 suppression.
- Correct and conservative. Peers are filled in `build_ssa_for_entry`, which `build_ssa` and `build_ssa_with_config` also go through, so no SSA entry point misses them. Handlers and procedure bodies are never root_frame.
- nit, ssa.rs:~3485 / cfg.rs:347: this is a second model for "bare == `::` at top level". The existing widget-option path defines both spellings under `top_level` (tests `build_ssa_top_level_*_defs_both_spellings`); this PR abstains under the new `root_frame`. The PR justifies the choice. Worth a one-line cross-reference so the two do not drift. Note also that `top_level` alone, used by the widget path, ignores the namespace.
- Test: CLI `value_transfers_cli::root_frame_spellings_of_one_variable_see_each_others_writes` runs against tclsh. Good.

## 2860: dead-store removal takes the whole line (#2216). MERGE
`emit_dse_entries` now uses `line_delete_span`. `line_delete_span` takes the line only when the statement owns it: a `\n`, CRLF or EOF must follow, and the line start must be reached through blanks only. Otherwise it returns the exact span.
- Verified: a shared line, a braced body on one line (`{ set x 1 }`), a trailing `;` and a trailing comment all fall back to the exact span (spans.rs:140,146).
- nit: for coupled O109 and O127, `set max 1 ;# note` now leaves `<indent> ;# note`. The PR acknowledges it. This is cosmetic and still valid Tcl.
- Tests: a CLI test and a unit test. The samples are regenerated.

## 2869: a condition's upvar callee counts as an alias observation (#2415). MERGE
`condition_out_vars` adds upvar defs to `alias_observed_vars`. `upvar_effects_from_commands` now takes `EvaluatedCommandSubstitutions::all_commands()`, which already exists on base (ir_helpers.rs:1254), so `catch {bump n}` scripts count too.
- Correct and conservative. The added set is whole-function, matching the statement path.
- Test: a CLI tclsh differential over 6 programs plus the `catch` refusal case. Good.

## 2828: realm applies namespace import/forget in scope and order (#2287). MERGE
The global import pre-pass is replaced by an in-walk `ImportScan`, which handles force, collision, later definitions, forget (`FactBinding::Vacated`), relative patterns and a lazy export index. The registry's `NamespaceTransition::Import` gains `force: bool`.
- The logic matches Tcl's rules as described. `Vacated` is filtered in `fact_at`, so the `unreachable!` at the `RealmBindingFact` mapping is sound.
- nit, realm.rs:1130: at `::`, a pattern tail the dialect already provides is skipped and the loop continues. Without `-force`, Tcl raises "already exists" and stops that pattern. The impact is limited to head identity and highlighting. Unverified that any registry export hits this.
- Merge note: `Import { .. force }` is a public enum-field addition. Any other open PR that destructures `Import { namespace, patterns }` without `..` will fail to compile after this lands. 2867 uses `_ =>`, so it is fine.
- Cohesion: the realm and `ModuleCommandBindings::namespace_resolution` remain two import models. `force` is read only by the realm; trust still treats an import as resolution opacity. The duality predates this PR and is acceptable, but it should be noted.
- Test: LSP e2e semantic-tokens test, red first. Good.

## 2867: proc defines only in a namespace known to exist (#2424). MERGE (should-fix follow-ups)
Adds a must-set `existing_namespaces` to the may-binding lattice:
- seeded from the registry's shipped-builtin namespaces and the document's declared names;
- `namespace eval` and a qualified `rename` target add to it;
- joins, loops and conditional regions intersect, a call keeps the caller's set less any namespace the callee may delete, and `namespace delete` prunes the subtree.

A `proc` outside the set becomes a may-definition: {old binding, new}.
- tclsh 8.4, 8.6 and 9.1 confirm the rules: `proc ::q::x` raises "unknown namespace"; `rename` and `interp alias` create the target namespace; after `namespace delete`, `proc` raises.
- Soundness: every way of losing information shrinks the set, and the set only gates exactness. Opaque and computed-head events already set the sticky `opaque_domain`. I found no over-approximation.
- should-fix (precision, unmeasured): a per-file analysis of a file whose namespace is created elsewhere (`package require foo; proc foo::bar …`, or multi-file packages) now loses every exact call or fold to those procs. Unlike 2852/2860/2869, the PR has no corpus `tcl diag` / `tcl opt` diff. Ask for one before merging.
- should-fix (cohesion with 2870): `interpreter_namespaces` comes only from `ShippedBuiltin` specs, so `::tcl::string`, `::tcl::info` and others are absent whenever the registry carries no command there (2870's description says `::tcl::string::length` is not carried). Seeding from the same core-ensemble map that 2870 builds (`PRIVATE_TCL_NAMESPACES`) would keep the two registry facts consistent. It is safe today, because a may-binding still distrusts.
- nit: `BindingBaseline::eq` and `binding_fingerprint` ignore `interpreter_namespaces`. They are derived from the same registry generation, so this is probably harmless.
- Tests: a CLI tclsh test and an `optimiser_coverage` test, both red first, plus a lattice unit test.

## 2870: distrust an ensemble whose implementation command is rebound (#2423). MERGE (should-fix follow-up)
`CommandRegistry::ensemble_implemented_by` maps spec `implementation_namespace` and `PRIVATE_TCL_NAMESPACES` to their ensemble, and only for a tail the ensemble maps. `mutation_projection` and `collect_tampered_builtins` add that ensemble to the untrusted names.
- Correct for the reported cases. `observed_binding_is_the_builtin` reads the same `names`, so the value lattice sees it as well.
- should-fix, registry.rs:2871: nested ensembles are not mapped. tclsh 8.6 runs `proc ::tcl::binary::encode::base64 {s} {return HIJACK}` for `binary encode base64 abc` and prints HIJACK. The holder `::tcl::binary::encode` is not in the map, so `binary` stays trusted. `binary encode` is `pure: true`, so pure-call elimination may treat it as removable. No fold evaluator was found. `chan configure` → `::fconfigure` and `info object` → `::oo::…` are likewise unmapped; both are non-pure, so the impact is low.
- design nit, command_binding.rs:1196 and :4884: the fact is applied at projection time in two parallel places, not in the binding lattice. The per-point `binding_at` / `is_original_builtin_at` stay unaware of it. The consumers I checked (wasm backend.rs:1470/1489) also AND in `mutations.trusts`, so nothing unsafe follows today. One shared helper would avoid a third copy.
- Tests: a CLI test, red first, plus unit tests in both the registry and command_binding.

## 2864: a computed statement head distrusts expr (#2218). MERGE-AFTER-FIX
In the statement-level binding walk, a computed head (`$a $b $c`, `{*}$cmd`) now calls the existing `mark_computed_head_call`, as `[$cmd]` already did. This is consistent with the existing model.
- should-fix, command_binding.rs:2652, `ends_in_a_literal_command_tail`: the exemption and the contract doc claim that a head ending in a literal `::name` "names only a command with that tail, never rename". That is false when the tail is itself `rename` (or `proc`, `interp`, …): with `ns ""`, `${ns}::rename` is `::rename`.
  - tclsh 8.4, 8.6 and 9.0 run `set ns ""; ${ns}::rename ::expr ::realexpr; ${ns}::rename ::shadow ::expr; puts [double_expr 3]` and print `<[expr {$x * 2}]>`.
  - Unverified end to end (no build): such a head then takes the `for_head` path as a non-literal spelling and, as far as I can see, applies no rename transition. O115 would then still fire, as in the issue.
  - Fix: exempt only when the tail is not a registry command with command-binding transitions, or let the gap stand and drop the "never rename" claim from the doc.
- Precision note: any `$obj method` statement now withdraws O101/O115/O129 file-wide. This is intentional, matches the `[$obj …]` behaviour, and is documented.
- The test change in `optimiser_codegen_residual` is justified: the old comment named this exact gap.
- Test: CLI `opt_keeps_the_nested_expr_a_computed_head_may_rebind` against tclsh 8.4 to 9.1.

## 2856: an assignment's target word substitution (#2339). MERGE
`evaluated_command_substitution_surfaces` reads an unbraced target word (AssignConst, AssignExpr, AssignValue, Incr) ahead of the value word. `evaluate_embedded` declines a host whose target runs a command.
- Order is correct, since Tcl substitutes the target before the value. Elimination already refuses to remove a store whose index contains `[` (elimination.rs:573). `target_word_runs_commands` uses `contains('[')`, which over-declines on `\[`; that is conservative.
- Synergy with 2869: target-word callees flow into `all_commands()`.
- Test: CLI tclsh differential with a braced-target control.

## 2840: an iRules handler runs in its lowered namespace (#2356). MERGE
Adds `ir::Procedure::execution_namespace`, set by lowering: the proc body namespace for a `proc`, the `when`'s namespace for a handler. `execution_namespace_for_qname` is removed. The roots, the CFG timeline, upvar/global-write scans, interprocedural transfer (hashed into `revision_of`), the emitter, `specialise_factories` and the lsp-db `FnLatticeKey` all read the stored value. The new `build_cfg_procedure_with_upvars_and_config` is used.
- Correct. Handlers are not `root_frame` under 2852, so the two PRs do not interact.
- nit: `inline_uplevel::namespace_of`, `inlining::root_namespace_of` and `command_binding.rs:2244` (body units) still derive the namespace from the qname. For a handler this yields `::when`, which falls back to `::` for any name, so it is harmless. The PR lists these sites as deliberate.
- Merge note: the new required fields on `ir::Procedure` and `LatticeRequest`, and the `FnLatticeKey.qname` → `procedure` change, will break any other open PR that builds these structs. None in this set does; check 2850/2879/2881.
- Tests: a compiler owner test and a CLI `tcl opt --dialect f5-irules` test, both red first.

## Cohesion
- Binding-trust model. 2864 reuses `mark_computed_head_call` and 2867 extends the may-binding lattice (`existing_namespaces`, may-set {old, new}); both live in the owner. 2870 instead expands untrusted names at projection time, in two places. That is acceptable, but it is the one PR that expresses "may be rebound" outside the lattice; prefer one helper. None of the three introduces an unsafe rewrite that I could verify. The remaining gaps (2864's `${ns}::rename`, 2870's nested ensembles) predate these PRs and are not regressions.
- 2867 and 2870 add sibling registry facts (`interpreter_namespaces`, `ensembles_by_implementation`) to `EffectiveRegistrySemantics` at the same lines. Their seeds should agree: the core-ensemble namespaces should also count as existing namespaces.
- Two import models, realm (2828) and `namespace_resolution` (trust), are pre-existing. 2828 widens only the realm's.
- Two root-frame alias models: 2852's abstaining `root_frame_peers` and the existing widget-option dual-defs under `top_level`.
- SSA/CFG: 2856 → 2869 compose cleanly. 2852's cfg_builder hunk (~3625) and 2840's (~3627) are separate lines and should merge cleanly. 2869's hunks are far from both.

## Order
- Expect textual conflicts, all trivial: 2867 vs 2870 in `tcl-registry/src/registry.rs` (struct field, the build loop after `let Some(spec)`, the constructor, the tests block); 2864 vs 2870 in the same paragraph of `docs/design/contracts/command-binding-and-aliasing.md`.
- 2828 is an enum API change (`Import.force`) and 2840 adds required struct fields (`Procedure.execution_namespace`, `LatticeRequest.execution_namespace`, `FnLatticeKey.procedure`). Land them early and rebase dependants. Within this set nothing breaks.
- 2856 before 2869 is preferable but not required.
- 2852 and 2860 both touch elimination.rs in disjoint hunks; land them in either order (2881 is outside this set).

## Structural commonalities

1. **"May this head be rebound or unknown?"** (command-binding trust)
   - 2864 `statement_head_is_computed` / `ends_in_a_literal_command_tail` → `mark_computed_head_call`. This duplicates the computed-head test that `apply_embedded_command_transition` already applies to `[…]`.
   - 2867 `may_be_unbound`, `namespace_exists` and the may-set {old, new} in `apply_may_binding_transition`.
   - 2870 `names.extend(registry.ensemble_implemented_by(name))`, copied into both `mutation_projection` and `collect_tampered_builtins`.
   - 2840 `command_binding_site_is_exact`, now fed the stored `Procedure::execution_namespace`.
   - 2828 the realm's own `ImportScan` collision and forget logic, separate from `ModuleCommandBindings::namespace_resolution`.
   - Owner: `command_binding::ModuleCommandBindings`. Give it one "head identity" classifier (literal / qualified-tail / computed) that both the statement walk and the embedded walk call. Add one `untrusted_names_for(changed_key)` helper that both projections, and the flow-sensitive `State`/`binding_in`, use for derived dependents such as ensembles. Put the registry-derived seeds (`interpreter_namespaces`, `ensembles_by_implementation`) in one `EffectiveRegistrySemantics` "namespace/ensemble topology" built once and seeded consistently.
   - Timing: the 2870 helper (two identical call sites) and the shared 2867/2870 registry seed are small and touch lines both PRs already conflict on, so do them **at merge**, while resolving that conflict. The head classifier shared between statement and embedded walks, and the realm vs `namespace_resolution` unification, are **follow-ups**.

2. **Alias peers for one variable cell**
   - 2852 `SsaFunction::root_frame_peers` is added by hand to five escaping sets: `sccp::escaping_names`, `propagation::run_load_forwarding`, `chain_fold::protected_vars`, `shimmer::sharing::find_sharing_warnings` and `type_infer::propagate_types_in_module`. It is also checked in `store_observed_outside_ssa`, `store_is_seen_elsewhere` and `UndefSuppression`.
   - Existing parallel mechanisms are `var_observability::escaping_var_names` (scope aliases), `scan_scope_aliases`, and the widget-option dual-defs under `cfg::Function::top_level` in ssa.rs.
   - Owner: `var_observability::VarObservability`. Have `escaping_var_names[_with_owned]` include the root-frame peers itself, computed from `cfg.root_frame` and the CFG's names, so that every consumer that already asks for escaping names gets them and the five `extend` lines disappear.
   - Timing: **follow-up**. 2852 is correct as written. Do it soon, though: any new escaping-set consumer that forgets the extra `extend` reopens #2305.

3. **Store observers in `optimiser/elimination.rs`**
   - 2852 adds `fu.ssa.has_root_frame_peer(var)` into `store_is_seen_elsewhere` and `store_observed_outside_ssa`.
   - 2869 feeds `cfg.alias_observed_vars`, which `store_is_seen_elsewhere` reads.
   - 2881 (outside this set) introduces `StoreObservers::of(fu, registry)`, which replaces the `scope_aliases` argument of `store_is_seen_elsewhere`.
   - 2860 changes only the rewrite span and adds no observer.
   - Owner: 2881's `elimination::StoreObservers`. Fold in root-frame peers (from 2852) and `alias_observed_vars` (2869's source) so that `store_is_seen_elsewhere` takes just `(fu, chain, &observers)`. `store_observed_outside_ssa`, also used by W211/W220, should then become a method on the same type.
   - Timing: 2852 and 2881 conflict in `store_is_seen_elsewhere` anyway, so resolve it **at merge** by moving 2852's check into `StoreObservers`. The 2869 part is a follow-up.

4. **Statement substitution surfaces**
   - 2856 `ir_helpers::substituted_target_word` / `target_word_runs_commands` adds the target word to `evaluated_command_substitution_surfaces`.
   - 2869 switches the upvar-effect callers to `EvaluatedCommandSubstitutions::all_commands()`.
   - Both are correct, and both say "every command a statement runs in this frame". `upvar_effects_from_commands` still accepts a generic iterator, and `evaluate_embedded` keeps its own target-word guard.
   - Owner: `ir_helpers::EvaluatedCommandSubstitutions`. Expose `all_commands()` as the only view for variable effects, and give it a "target word ran commands" bit that `evaluate_embedded` reads instead of re-scanning the target text.
   - Timing: **follow-up**.

5. **Execution namespace of a body**
   - 2840 stores `Procedure::execution_namespace`, but `inline_uplevel::namespace_of`, `inlining::root_namespace_of`, `specialise_factories::namespace_of` (used for synthesised procs), `cfg_builder::command_namespace` (used by `build_cfg_function_with_upvars_and_config`) and `command_binding.rs:2244` (body units) still derive it from the qname.
   - 2867's `procedure_namespace(qname)` is the definition-site namespace, which is a different concept, correctly.
   - Owner: `ir::Procedure::execution_namespace` and `ir::BodyUnit::execution_namespace`. Remove the qname-derived helpers.
   - Timing: **follow-up**. Harmless today.
