# #2259 reconcile: draft vs 2e2bc37229

**Base:** `/home/user/wt-2259`, branch `g7-2259`, rebased onto origin/rust `b91eb08575`. Stash pop was clean. Nothing compiled. `rustfmt --check` passes on all 17 changed `.rs` files (`catalogue.rs` needed formatting).

## Per-file decisions
- **upvar_.rs, namespace_.rs:** both versions had the same layouts. Kept the draft's comments.
- **arg_role.rs:** kept the draft's wording. The commit's "a cell another frame owns" is wrong for `upvar 0` and `namespace upvar`.
- **catalogue.rs, fields.md:** kept the draft's "names the cell an alias links to", for the same reason.
- **rename_safety.rs, semantic_tokens.rs, registry.rs tests:** kept the draft's. Its tests cover everything the commit's tests do. The commit's semantic-tokens unit test is redundant with the draft's.
- **Kept, draft only:** `upvar.tclspec` port (needed for `spectcl_ports` parity), the analyser `VarCell` sites, and the CLI/e2e tests.

## Folded in from 2e2bc37229
- **resolved_invocation.rs pairing:** this API does not exist on rust. The equivalent is `var_scoping::scope_alias_declaration_indices`. I replaced its `"upvar"`/`"namespace"` name match with role-based pairing: a local is dropped when the word before it is a computed `VarCell`. New test: `scope_alias_declarations_pair_each_local_with_its_cell`.
  - Side effect: var_scoping.rs now has 0 registry-axes sites. I removed its `RATCHET` pin, added it to `CLEAN_FILES`, and hand-edited `docs/generated/registry-axes.md` to match.
- **original.rs, produced_prefix.rs, resolved_invocation test expectations:** these files and APIs (`expanded_role_extents`, `ProducedPrefix`, `facts_after_success`) do not exist on rust, so there is nothing to change. rust's resolved_invocation tests use `contains`, and the sweep derives its expectations, so none break.

## Other role lists updated
- `minimize.rs` `variable_name_positions` now includes `VarCell`, so `tcl minimize` renames an otherVar together with its cell. New assertion in `the_registry_says_which_words_name_a_variable`.
- `kcs-feature-semantic-tokens.md` and the `types.rs` doc reflow.
- **Checked and correctly left without `VarCell`:** SSA/var_refs, W212, param_traits, runtime `compiled_locals`, dynamic_names, script_binds, extract_proc, stub roles.

## Regenerate (you)
- `cargo xtask pack-goldens`: upvar.snap's spec digest changes.
- `UPDATE_REFERENCE=1 cargo test -p tcl-spec-studio --test reference_doc`: confirms the hand-edited fields.md.
- `cargo xtask registry-axes --check`: if it reports drift, run `cargo xtask registry-axes`.

## Remaining risks
- **Wider refusals:** a candidate document with `upvar 1 $name v` now refuses namespace-variable renames.
- **Alias index:** the issue asks it to read the role. It still uses the analyser's alias links.
- **Compiler barrier:** the dynamic-name barrier still ignores `upvar 0 $n x`.
- **Stale doc:** `insert_ref_var_overrides` still claims upvar has no `RepeatedArgLayout`.
- **Not run:** the new minimize expectation and the CLI test's W211 line (21) are unverified.
