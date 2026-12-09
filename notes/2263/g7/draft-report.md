# #2263: nested `[unset x]` read but not killed

Worktree `/home/user/wt-2263` (branch `g7-2263`). Not committed.

## Root cause
`rust/tcl-registry/src/registry.rs:5323-5332` (origin): `variable_write_projection` returns the default for `DESTROYS_VARIABLE`. `rust/tcl-compiler/src/ir_helpers.rs:1096-1111` `variable_write_effects_from_commands` is the one source of nested defs for every host: Call merge, word effects, conditions, foreach list, switch/return/catch headers, `ssa::nested_writes` and global summaries. So `[unset x]` added a read but no def, and SSA kept forwarding the old version.

## Change
- `invocation_words.rs` and `lib.rs`: new `VariableDestroyProjection`.
- `registry.rs:5281`: new `variable_destroy_projection`. It returns the `VarWrite` targets of a resolved `DESTROYS_VARIABLE` call and is opaque for a computed head.
- `registry.rs:5313`: new helper `named_variable_cells`, shared with `variable_read_projection`.
- `ir_helpers.rs:1120`: destroy targets go into both `names` (def) and `read_names` (existence read).
- `ir_helpers.rs:1085`: `destroyed_variables` now delegates to the projection.

## Why it is sound
- **Never Bound.** No store names these defs, so SCCP `defs_from_placed` widens them to Overdefined plus `Set(MayBound)`. Only the ordered pair path (`set r [unset x]`) can place `Unbound`, and only once the unset has provably run.
- **Existence.** The name is both read and def. SSA `uses_in_call` therefore makes it a by-name read of the prior version, so `set x 1` stays (`unset` raises on a missing variable).
- **One query.** Read and destroy targets both come from `named_variable_cells(.., VarWrite)`. The unit test asserts they are equal.
- **May-kill.** Consumers widen, they do not kill. A caught or short-circuited unset leaves `x` unknown.
- **Globals.** The call's global summary puts `g` in `alias_observed_vars`, so elimination keeps `set g 1` (`elimination.rs:1243`).
- **Unchanged.** `dict unset` and `array unset` are unaffected; `[unset $n]` stays with `dynamic_names`.

## Tests
- `registry.rs:12314` `variable_destroy_projection_names_only_a_destroyers_targets`.
- `ir_helpers.rs:2192` `variable_write_effects_define_and_read_an_unbinds_targets`.
- `tcl-cli/tests/value_transfers_cli.rs:2199` `opt_forwards_no_value_past_a_nested_unset`:
  - 11 hosts, including the witness, `set r`, `if`, `foreach`, `expr`, `switch`, a later word, top level and a global through a proc.
  - 2 `info exists` programs.
  - 5 controls: catch-skipped, short circuit, `array unset`, `dict unset` and a caught `set`.
  - Checks: structural asserts plus a tclsh 8.4+ differential.

The base binary miscompiles all hosts and both existence programs.

## Unverified
- **Not compiled or run.** I ran no cargo. Only `rustfmt --check` was run, and it is clean.
- **No W210 at `puts $x`.** W210 kills only on statement-level destroys, and its code is owned elsewhere, so I left it alone. `Unbound` on the `set r` pair path is inferred from reading the code, not observed.
- **Interprocedural gap.** `destroys_a_variable` (`interprocedural/transfer.rs:1859`) sees direct calls only. It looks shielded, because qualified globals are MayBound, but I did not change it.
- **Type inference.** A Call host's lone extra def is typed as the host's return type, as `puts [incr x]` already is. This affects analysis only.
- **Separate pre-existing bugs, not fixed:**
  - `interp alias` heads inside substitutions are not projected.
  - An `lmap` body inside a substitution is not descended: `set l [lmap i {1} {incr x}]; puts $x` becomes `puts 1`.
- **Existing tests.** I have not checked for tests that pin the old behaviour.
