# #2430 — group 9 reproduction (2026-12-08)

Base: `origin/rust` 79857da2. Worktree `/home/user/wt-2430`, branch `claude/group9-2430`,
`source scripts/dev/agent-build-env.sh` (target `/home/user/wt-2430/target`).
Build: `cargo build -p tcl-cli -p tcl-vm-cli -p tcl-lsp-server --bins` (binaries 21:04 UTC).

## Archived drafts

`patches/2430/candidate.patch` (base 56471ee98, worktrees.tsv row 55) changes
`ConstSubstCtx::availability` from `&ResolvedContext` to `SurfaceQuery` and wires it into codegen
(`codegen/values.rs`), SCCP (`value_transfer.rs`) and the analyser (`analyser/handlers.rs`).
Its tests: codegen unit `value_fold_respects_subcommand_availability`, VM e2e
`string_substitution_uses_the_release_subcommand_surface`, CLI
`opt_does_not_propagate_the_result_of_an_unavailable_subcommand`. Not applied blind: current rust
still passes `availability: None` at those three sites and `&ResolvedContext` at the two optimiser
sites, so the shape is reviewed against current code below.

## Witnesses

exact.tcl `puts [string cat a b c]`; reverse.tcl `puts [string reverse abc]`;
vm.tcl:
```tcl
set sub cat
puts [list [catch {puts [string cat a b c]} static] [string match {*"cat"*} $static]]
puts [list [catch {puts [string $sub a b c]} dynamic] [string match {*"cat"*} $dynamic]]
puts [list [catch {string cat a b c} direct] [string match {*"cat"*} $direct]]
```
sccp2.tcl:
```tcl
proc p {} {
    if {[catch {set x [string cat a b c]}]} {set x abcdef}
    set y [string length $x]
    return $y
}
puts [p]
```

## tcl opt --profile full --dialect tclX (fresh) vs pinned tclsh

`optcmp.py target/debug/tcl FILE` runs original and rewritten source under the matching tclsh and
compares stdout, stderr and exit. exact, reverse, sccp and sccp2: SAME on 8.4.20, 8.5.19, 8.6.18,
9.0.5, 9.1.0. The exact O129 fold declines under 8.4/8.5 (fixed earlier, unit test
`o129_declines_a_string_subcommand_the_release_lacks`). The SCCP rewrite of the sccp witness under
8.4/8.5 propagates `set y 3` / `return 3` after the raising `set x [string cat a b c]`, which stays,
so the rewrite is unreachable rather than observable.

## TclVM (fresh `target/debug/tclvm --tcl-version X`) vs tclsh — REPRODUCED

| witness | release | tclvm | tclsh |
| --- | --- | --- | --- |
| exact | 8.5 | `abc` exit 0 | `unknown or ambiguous subcommand "cat"…` exit 1 |
| vm | 8.4, 8.5 | `abc` / `0 0` / `1 1` | `1 1` / `1 1` / `1 1` |
| sccp | 8.4, 8.5 | `0` / `3` | `1` / bad option or unknown subcommand message |
| sccp2 | 8.4, 8.5 | `3` | `6` |
| all | 8.6, 9.0, 9.1 | agree | |
| reverse | 8.4 | agrees (error) | |

The VM codegen value fold (`CodegenCtx::try_emit_constant_fold`, `codegen/values.rs:88`) passes
`availability: None`; `CommandRegistry::resolve_call` selects a subcommand without consulting its
surface, so an unavailable subcommand folds.
