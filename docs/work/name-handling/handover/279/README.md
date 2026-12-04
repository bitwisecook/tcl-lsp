# Item 279: binding below lowering and analysis

**[completed]** 4 December 2026. Started 4 December 2026 from `6de65df628` (`origin/work`, item 250 completed). The design is [step 7 of the compiler split](../../../../design/compiler/crate-split/07-binding-fixpoint.md) (§ *Breaking each edge*, § *Binding's interface for the loop*, work list steps 2 and 4); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md). Related handovers: [250](../250/README.md), [252](../252/README.md).

Done when (plan): `module-back-edges.tsv` has no row from a binding module into a lowering, SSA or analysis module, and the fresh-versus-incremental fixpoint check of spike 94 gives the same results before and after.

## Survey at `6de65df628`

`cargo xtask module-layers`: `tcl-binding` 66 references in 28 pairs, all into lowering, SSA, analysis, unit and optimiser modules (`command_binding → ssa` 17, `→ ssa::source_view` 6, `→ optimiser` 3, `→ compilation_unit` 2, `→ connection_scope` 2, `→ var_escape` 2, `→ value_transfer::queries` 2, and one each into `cfg_builder`, `lowering`, `shimmer`, `value_transfer`; `registry_invocation → ssa::source_view` 4, `→ object_types` 4, `→ compilation_unit` 2, and one each into `lowering`, `lowering_hooks`, `side_effects`, `ssa`, `var_escape`; `dynamic_names → value_transfer::queries` 4; `ir_helpers → var_escape` 2, `→ ssa` 1, `→ value_transfer::queries` 1; `math_function_binding → optimiser` 1; `place_bridge → memory_ssa` 1; `ssa::uses → lowering_hooks` 1; `word_subst → lowering_hooks` 1, `→ value_shapes` 1). The whole report: 408 references in 72 pairs. `tcl_expr_eval` and the IR rebasing had already moved (items 280 and 252). Spike 94's probe (`binding_value_fixpoint_probe.rs`) and its hook had been deleted under item 264a.

## As built

Commits `1fbcdeedb3` (the moves), `50bbe32cb9` and `816e71e766` (the loop), and the close-out commit (`git log --grep "item 279"`).

- **Moves** (by the edge table's classes; the design's *As built* lists each): SSA readers become `ssa::DiagnosticVersion` over binding's `DiagnosticReadAdvice`; `matches_point`, `matches_source_point` and the static read alternatives take source tokens (`DirectSourceReadPoint`); syntactic scans move into binding (`word_subst::{word_content_base, single_expr, command_substitution}`, `ir_helpers::substitution_inventory`, `place_bridge::clobber`, `command_binding::{argument_slots, source_word_plans, source_may_writes}`, `trace_registrations::insert_outer_name`, `var_resolve::event_resolve_context`); `declared_surface_package_loader` into `trusted_packages`; `source_body` to `cfg_builder::LogicalFrameSourceBody`; `CommitState` to `tcl_model::commit_state`; `normal_handler_effect_regions` and `lift_registry_target` to `tcl_model::side_effects`; `MAX_OPTIMISER_WALK_DEPTH` to `tcl_source::limits`; the unit edges behind `OriginalSourceRequestIdentity` and `OriginalFunctionMetadataOwner`; the collection receiver candidates to `source_structure` and `original_project_receiver_class_in_unit` to `object_types`.
- **The loop.** `command_binding::{ProvedOperands, ProvedValue, with_proved_operands}` (`command_binding/fixpoint.rs`); `SourceCommandBindings::analyse_with_proved`; the hook in `source_arguments.rs`; the proved fingerprint in `SourceAnalysisCacheKey` and the point history key; `CompilationUnit::build_to_binding_fixpoint`, `BindingFixpoint` and `BINDING_FIXPOINT_ROUNDS` (`compilation_unit/binding_fixpoint.rs`).
- **Tests.** `tcl-compiler-it` `it_5::binding_fixpoint` (new, public API only): a proved operand answers an open read, another document's does not, and the memo keeps supplies apart; spike 94's eight cases converge in the rounds the probe measured; the computed level's supply is `#0` and changes the retained realm; under each final supply the analyser's fresh and incremental walks retain equal realms; a body with nothing to prove takes one round. Test files touched otherwise: two path-only imports (`source_structure_project_class_cards.rs` in `tcl-compiler-it`, `receiver_source_tests.rs` in `tcl-lsp-it`); the two inline `original_slots` tests moved unchanged with their code to `command_binding/argument_slots.rs`.
- **Ledgers.** `module-back-edges.tsv` regenerated (`module-layers --write`); the owner-resolution manifest names `command_binding/source_may_writes.rs`; two proof pages name `command_binding/argument_slots.rs`; `retired_api_gate` rejects `source_structure::original_project_receiver_class_in_unit`. No crate gained a dependency, so `deny.toml`, `crate-roles.tsv` and the host lockfiles are unchanged.

## Evidence

- `cargo xtask module-layers`: before, `tcl-binding` had 66 references in 28 pairs into lowering, SSA, analysis, unit and optimiser modules; after, it has no back-edges and "can be extracted". The whole report went from 408 references in 72 pairs to 340 in 43. `module-back-edges.tsv` lost the 29 binding rows.
- `make xtask-gates`: 50/50. Workspace `cargo clippy --all-targets -- -D warnings`: clean. `check-host-lockfiles` and `check-name-resolution-proofs`: pass.
- `test-cleanup --check` reports rows added upstream by the server extraction (item 290); the one row this item touched (`command_binding/argument_slots.rs::tests`, moved from `original_slots.rs`) is updated. Those two inline tests stay as owning-crate unit tests: they are proof-linked and read `pub(crate)` slot purposes that have no public observation, and visibility was not widened for them.
- `tcl-compiler-it` `it_5::binding_fixpoint`: 5/5 pass.
- `-it` suites at HEAD against item 250's runs (failures; "HEAD-only" checked on the upstream base `1138f0a294`, which has every upstream change and none of this item's):

  | Suite | Item 250 | HEAD | HEAD-only | Reproduced on base |
  |---|---|---|---|---|
  | `tcl-compiler-it` | 1,582 | 1,582 | 0 | - |
  | `tcl-codegen-it` | 108 | 108 | 0 | - |
  | `tcl-vm-it` | 58 | 58 | 0 | - |
  | `tcl-lsp-it` (was `tcl-lsp-core-it`) | 1,365 | 1,380 | 16 | 16 of 16 |
  | `tcl-lsp-server-it` | 37 | 37 | 2 | 2 of 2 |

  No failure appears only at HEAD. The `tcl-lsp-it` and server differences come from upstream (the crate was renamed and the server extracted since item 250).
- Bytecode: `tcl dis` at base `6de65df628` and at HEAD on 39 files (tcllib and the Tcl test trees) for 8.4, 8.6, 9.0 and 9.1: 156 of 156 outputs identical. `tcl explore --json` varies between two runs of the same binary at both commits, so it was not compared.
- Base and HEAD worktrees share one target directory, and cargo hashes path crates relative to the workspace, so a build in one tree can reuse the other's artifacts. Touching the changed files before each build forces the right rebuild.

## Departures from the design

1. **Production builds do not run the loop.** Binding takes the input and the unit has the driver, but no existing build calls it, so behaviour is unchanged. Turning it on changes outputs where SCCP proves an open read and needs its own oracle evidence (item 582).
2. **A scoped supply, not a parameter.** Lowering and the analyser start binding interpretations from many places; `with_proved_operands` reaches every interpretation on the thread, as the probe's round did. `analyse_with_proved` takes the frame (like `analyse_image_in_frame_with_options`) and an `Arc<dyn ProvedOperands>`.
3. **`open_read`.** Binding reports the reads it left open, so the driver proves only those and its round count matches the probe's. Each fixpoint build numbers its supplies, so the memo never answers a round whose open reads the build has not seen.
4. **The probe check is a contract test.** The probe was deleted under item 264a; `it_5::binding_fixpoint` checks the spike's rounds and fresh-versus-incremental agreement through public APIs. The spike's re-bound site counts are not reproduced (no public site projection); the computed-level case asserts the realm changes instead.
5. **Old paths re-export.** The moved items stay reachable at their old public paths; only `source_structure::original_project_receiver_class_in_unit` is retired (item 583).
6. **`OriginalSourceRequestIdentity`** is a type-erased allocation identity, like item 250's `ProducerAdvice`; item 572's content key would replace it.

## Leftovers

- Item 582: production builds run the fixpoint.
- Item 583: retire the old-path re-exports.
- Items 572 and 573 (from item 250) stand.
- The release-build latency measurement in design 07's *Verification* was not taken.
