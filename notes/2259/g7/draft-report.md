# #2259 draft: an ArgRole for the `otherVar` of `upvar` / `namespace upvar`

Worktree `/home/user/wt-2259` (branch `g7-2259`), uncommitted. Cargo was not run.

## What was broken
1. **Highlighting.** A literal otherVar was painted as `string`: no role pointed at it.
2. **Rename safety (the real hazard).** The namespace-variable rename hazard scan only asks about `VarWrite`/`VarRead` words, so a computed otherVar was invisible to it. Example: `upvar #0 $v local` in the declaring file, with `p ::mypkg::version` → 1 (tclsh 8.6.18 and 9.0.5). Renaming `::mypkg::version` went ahead, and afterwards the call fails with `can't read "local"`. The alias index only refuses computed **`namespace upvar`** cells.
3. **SSA, W210 and W211 were not broken.** `$v` was already an ordinary read.

## Change
- **New role.** `ArgRole::VarCell` in `tcl-registry/src/arg_role.rs`. `names_variable()` returns `false` for it, so it creates no local read, write or SSA definition.
- **Registry layouts:**
  - `upvar`: VarCell at `stride 2, exclude_trailing 1, optional_leading_word`.
  - `namespace upvar`: `strided(VarCell, 1, 2)`.
- **SpecTcl:**
  - `catalogue.rs` has the new `ARG_ROLES` row and witness arm.
  - The `upvar.tclspec` port has the new `repeat VarCell …` line. `lowering_hook` stays on line 45.
- **Docs:** `fields.md` (row), `command-registry.md` and `workspace-indexing.md`.

## ArgRole consumers
**Updated:**
- `semantic_tokens::insert_var_role_overrides`: a VarCell word is painted as a variable reference, with no `declaration` modifier.
- `rename_safety::namespace_variable_rename_hazard`: added to its role list.
- `analyser::record_dynamic_variable_name_sites`: records VarCell sites with `writes: false`. This only narrows refusals, so `set n other; upvar #0 $n x` is not refused.

**Unaffected.** Every other consumer either asks for specific roles or calls `names_variable` / `carries_script` and similar, or ends in a `_` arm. Examples: SSA, var_refs, W212, the dynamic-name barrier, extract_proc, completion. The only exhaustive matches are in `arg_role.rs` and the catalogue witness, and both are updated.

## Tests
- **Registry:** `registry::tests::upvar_other_vars_carry_the_cell_role`.
- **Core semantic tokens:**
  - new: `upvar_other_vars_are_variable_references_not_declarations`;
  - updated from `string` to `variable`: `upvar_local_names_are_variables`, `upvar_without_level_and_multi_pair`.
- **E2E semantic tokens:**
  - new: `test_namespace_upvar_other_var_is_a_variable_reference`;
  - updated: `test_upvar_and_dict_update_locals_are_variables`.
- **Hazard unit tests:** `tp_a_computed_upvar_other_var_refuses`, `tn_a_literal_or_proven_upvar_other_var_does_not_refuse`.
- **E2E rename:** `fp_namespace_variable_rename_refuses_beside_a_computed_upvar_cell`.
- **CLI:** `diag_upvar_other_vars_are_not_local_reads_or_stores`. It covers your `p` and `q`, a literal `namespace upvar`, a two-pair `upvar #0` and a control. The current binary already reports only the control's W211, so this is a regression guard.

## Unverified / follow-ups
- Nothing was compiled or run. `rustfmt --check` passes on every changed `.rs` file.
- **Needs regenerating:** `rust/tcl-spectcl/tests/golden/upvar.snap`, because its spec digest changes. Run `cargo xtask pack-goldens`.
- **Needs confirming:** I edited `fields.md` by hand to match the catalogue. Confirm with the `reference_doc` test.
- **Refusals widen.** A parameter-fed `upvar 1 $name x` in a candidate document now refuses the rename. This matches the `set $n` policy, and tclsh confirms reachability, but idiomatic code will refuse more often.
- **Hover, definition and references** on a literal `namespace upvar` otherVar still find nothing. That gap is in the analyser's recording, not in roles.
- **Stale comment, left as is:** `insert_ref_var_overrides` says upvar has no `RepeatedArgLayout` (already wrong before this change).
- **Not examined:** the compiler's dynamic-name barrier still ignores `upvar 0 $n x`.
