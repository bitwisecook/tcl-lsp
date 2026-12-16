# #2327: O125 sank a store past a write

PR [#3053](https://github.com/bitwisecook/tcl-lsp/pull/3053) on `claude/vibrant-bell-rjvyhf-2327`, merged at `rust` `e48bf4fc`.

## Cause

O125 sank a store to the first statement in a target body that *reads* its variable. If something wrote the variable before that read, the moved store ran after the write and overwrote it. The write could come earlier in the same body, in a nested arm, or in a command substitution of the `if` condition or the `switch` subject.

## Fix

`code_sinking::find_deepest_targets` returns no target when a statement before the first read defines the variable. A nested descent that would cross such a write anchors at the inner decision instead. `decision_condition_substitution_touches_var` reads the `if` and `switch` headers through `evaluated_command_substitutions`.

## Evidence

- Regression `sinking_never_moves_a_store_past_a_write` in `rust/tcl-cli/tests/value_transfers_cli_opt.rs` has 11 cases. Eight keep a witnessed store in place and three must still sink. Each runs as a tclsh differential under 8.4.20 to 9.1.0. All three issue witnesses were red on the base and are green with the fix.
- [`replay.sh`](replay.sh) on a clean debug build of the merged `rust` `e48bf4fc` covers the four prefix-free witnesses in [`fixtures/`](fixtures). It runs them on 5 releases with 5 profiles: 100/100 rewrites match the original on stdout, stderr, exit status and the result through `source`. In `nested-arm`, O125 still sinks the second store (`set v2 2`), which is safe. See [`replay-e48bf4fc.txt`](replay-e48bf4fc.txt).
