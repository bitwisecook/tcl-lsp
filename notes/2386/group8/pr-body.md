## Summary

Closes #2386. Also fixes the tracker's C147: a quoted argument seeded with its spelling.

#2567 fixed the `foreach` case from the issue. Two caller-seeding defects remained.

**A frozen loop kept the caller's seed.**

```tcl
proc p {l} {while {[llength $l]} {set l [lrange $l 1 end]}; return $l}
puts [p {1 2 3}]
```

tclsh 8.4–9.1 print an empty line. `tcl opt --profile full` rewrote the body to `set l {2 3}` and `return {1 2 3}`, which is a loop that never ends.

A `while` or `for` whose condition is a command substitution is lowered as a frozen loop, a `Statement::Barrier`. `widen_at_barrier` keeps version-0 seeds, and the barrier defined nothing the body writes. So the condition, the body and the code after the loop all read the caller's seed.

`cfg_builder::push_frozen_loop_script_effects` now adds may-definitions for the scripts' writes ahead of the condition and the barrier, as `emit_opaque_catch` already does for a `catch` body. The scripts are the body, plus a `for` loop's start and next scripts.

**A seed read the argument word's spelling, not its value.**

`CallSiteEvidence::record_call` took each word's text as the value it passes:

- a statement's or body-walked command's words kept their backslashes (`p a\tb`, `p "\{"`);
- a nested call kept its quotes (`[p "ab"]` seeded four characters);
- an expanded word (`p {*}{1 2}`) was seeded as one argument.

Examples: `proc p {a} {puts [string length $a]}; p "\{"` printed `1` under tclsh and `2` after the rewrite. `puts [p "a\tb"]` printed `3` under tclsh and `6` after the rewrite.

`unit_scope::received_arguments` now decodes each position through `registry_invocation::effective_invocation_word`. Every invocation query uses this decoder. A word that substitutes is an unknown value. A call with an expanded word is recorded as a caller whose arguments are unknown (`IndirectArgs::of`). Statements, body-walked commands (`CommandTokens::from_segmented`) and lifted calls (`record_lifted_call`) all read through it.

An archived draft for this issue put the loop's effects after the barrier. Its condition and body therefore still read the seed, and it also edited `ssa.rs`, which this change does not touch. I did not apply it; its test programs are kept in the regression test.

## Validation

- Regression through the product surface, `tcl opt` with tclsh 8.4–9.1: `rust/tcl-cli/tests/value_transfers_cli.rs::opt_seeds_parameters_with_what_the_callee_receives`.
  - Three frozen loops (`while`, `for`, and a `for` that writes in its start script).
  - Nine seeded spellings: escaped quote, tab escape, braced backslash-newline, nested quoted, nested escaped, nested braced backslash-newline, `catch` body, and expansion as a statement and nested.
  - A control (`kept`) that must still fold `return kept`.
  - The loop cases check the rewrite text before running it, so a stale seed fails the test rather than hanging it.
  - Red on `rust` 19214ec9. Under tclsh 8.4 the loop read the seed: the rewrite held `set l {2 3}` and `return {1 2 3}`.
- Differential runs of 32 programs: the issue's loops, the archived draft's cases and the C147 spellings. Each rewrite was compared with the original under tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 (stdout, first stderr line, exit status).
  - On `rust` 19214ec9, the frozen loops and every C147 spelling differed on every release.
  - With this change, all 32 match on every release, and `kept` still folds.
- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-compiler --no-fail-fast`
- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-cli --no-fail-fast`
- `make rust-check`
- `make prep-pr`

Not changed here (owned by the W210 work): W210 still reports `return $x` after a frozen loop that sets `x` as read before set, both before and after this change.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? Yes: a frozen loop now carries its scripts' may-writes, and call-site evidence records each argument's value, not its spelling.
- [x] If yes, I updated the owning design doc under `docs/design/compiler/` or
      `docs/design/contracts/`. (`control-flow-patterns.md` frozen loops; `interprocedural-call-site-seeding.md` § What a caller passes)
- [x] If I added or changed a diagnostic or optimisation code, I updated its
      page under `docs/kcs/codes/` and linked it from `docs/kcs/codes/README.md`. (O100 safety conditions; already linked)
- [ ] If I added a design doc, I linked it from `docs/design/README.md` (no new doc).

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3HJ9ATqUKVm2wX2mTo
