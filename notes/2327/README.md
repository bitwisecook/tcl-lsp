# #2327: O125 sank a store past a write

PR [#3053](https://github.com/bitwisecook/tcl-lsp/pull/3053) on `claude/vibrant-bell-rjvyhf-2327`, merged at `rust` `e48bf4fc`.

## Cause

O125 sank a store to the first statement in a target body that *reads* its variable. If something wrote the variable before that read, the moved store ran after the write and overwrote it. The write could come earlier in the same body, in a nested arm, or in a command substitution of the `if` condition or the `switch` subject.

## Fix

`code_sinking::find_deepest_targets` returns no target when a statement before the first read defines the variable. A nested descent that would cross such a write anchors at the inner decision instead. `decision_condition_substitution_touches_var` reads the `if` and `switch` headers through `evaluated_command_substitutions`.

## Evidence

- Regression `sinking_never_moves_a_store_past_a_write` in `rust/tcl-cli/tests/value_transfers_cli_opt.rs` has 11 cases. Eight keep a witnessed store in place and three must still sink. Each runs as a tclsh differential under 8.4.20 to 9.1.0. All three issue witnesses were red on the base and are green with the fix.
- [`replay.sh`](replay.sh) on a clean debug build of the merged `rust` `e48bf4fc` covers the four prefix-free witnesses in [`fixtures/`](fixtures). It runs them on 5 releases with 5 profiles: 100/100 rewrites match the original on stdout, stderr, exit status and the result through `source`. In `nested-arm`, O125 still sinks the second store (`set v2 2`), which is safe. See [`replay-e48bf4fc.txt`](replay-e48bf4fc.txt).

## Fix-forward (reopened for 2.2.8)

PR [#3082](https://github.com/bitwisecook/tcl-lsp/pull/3082) on `claude/vibrant-bell-rjvyhf-2327b`, merged at `rust` `c2241595`. Before the fix, the chunk-03 validator found 147 mismatching cells on `rust`: O125 still moved a store past a write nested in an earlier command of the target arm (loop bodies and conditions, `catch`/`try` scripts, handlers and result variables, inner `switch` arms, bare `expr` substitutions). `find_deepest_targets` now checks those statements with `statement_may_write_var`, which looks into evaluated command substitutions and every nested body.

On a clean debug build of `c2241595` ([`replay-c2241595.txt`](replay-c2241595.txt)):

- the validator gives 825/825 cells for #2327's 33 fixtures and 750/750 for #2952;
- [`replay.sh`](replay.sh) still gives 100/100;
- six of the seven legal-sinking controls and `control-nested-second-store` still sink under every profile that runs O125. `control-sink-cond-other-var` does not sink, and it did not sink before #3082 either: a statement between the store and the `if` blocks the move. That is a missed optimisation, not a soundness gap.
