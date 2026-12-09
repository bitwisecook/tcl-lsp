# #2386 (+ C147) — group 8

Base: `rust` 19214ec9. Branch `claude/adoring-planck-olsw6e-2386`, commit efb33bc1.
Archived draft `patches/2386/candidate.patch` (base 2026-12-06, test status unrecorded) reviewed and not applied: it put
the frozen loop's effects *after* the barrier, so the condition and body still read the entry seed (O129 still folds
`set l {2 3}`), and it edited an ssa.rs doc comment (group 7). Its test cases are kept in the new test.

## Reproduction (before, rust 19214ec9)

Frozen loops (`while`/`for` whose condition is a command substitution): `while.tcl`, `for.tcl`, `forinit.tcl`, `w2.tcl`
DIFF on 8.4–9.1 (`base-loop-optdiff.txt`): `proc p {l} {while {[llength $l]} {set l [lrange $l 1 end]}; return $l}`
became `set l {2 3}` in the body and `return {1 2 3}` — a loop that never ends (optdiff TIMEOUT). `kept.tcl`, `w1.tcl` MATCH.

C147, call-site seeding by spelling (`c147/`, `base-c147-optdiff.txt`): DIFF on every release for
`p "\{"` (q3), `p a\tb` (q4), braced backslash-newline (q6), nested `[p "ab"]` (l2, quotes kept: 4 chars), nested
`[p "a\tb"]` (l1), nested braced backslash-newline (l3), nested `[p a\tb]` (l4), `catch {p a\tb}` (b2), `if 1 {p "a\tb"}`
(b3), `foreach … {p "a\tb"}` (b6), and expansion `p {*}{1 2}` / `[p {*}{1 2}]` (e5/e4, 8.5+: the list seeded as one
argument).

## Cause

- A frozen loop is a `Statement::Barrier`; `widen_at_barrier` keeps version-0 seeds, and the barrier defines nothing
  the body writes, so the body's reads and the code after the loop read the caller's seed.
- `CallSiteEvidence::record_call` took each word's spelling as its value: statement and body-walk words keep
  backslashes; a lifted (nested) call's words keep their quotes; an expanded word was one position.

## Fix

- `cfg_builder::push_frozen_loop_script_effects`: ahead of the `<cond>` call and the barrier, the body's (and a `for`'s
  start/step scripts') writes as `ArmWrites` may-definitions (plus barrier/unseen markers), as `emit_opaque_catch` does.
- `unit_scope::received_arguments`: each position's value through `registry_invocation::effective_invocation_word`
  (`None` where it substitutes); an expansion makes the call an unknowable caller (`IndirectArgs::of`). Used for
  statements, body-walked commands (`CommandTokens::from_segmented`) and lifted calls (`record_lifted_call`).

Regression: `rust/tcl-cli/tests/value_transfers_cli.rs::opt_seeds_parameters_with_what_the_callee_receives`; red on
the base (`red.log`, 8.4: "the loop reads the seed", rewrite `set l {2 3}` / `return {1 2 3}`), checked on the
rewrite text before running so a stale seed cannot hang the test.

## After

`fix-loop-optdiff.txt`, `fix-c147-optdiff.txt`: all 32 programs MATCH on 8.4–9.1; `kept.tcl` still folds
`return kept`. `notes/2390/group8` o100q3/o100q4 MATCH; adj2 now seeds `{` correctly (`lindex \{ 0`) and differs only
by O103 folding past the raising `lindex`, which #2390 (PR #2825) fixes.

Observation (group 6, not changed here): W210 still reports `return $x` after a frozen loop that sets `x`
(`w1.tcl`, `w2.tcl`) as read before set, before and after.

## Gates (efb33bc1)

- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-compiler --no-fail-fast` — EXIT 0, 10527 passed, 0 failed (`2386-compiler-summary.log`)
- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-cli --no-fail-fast` — EXIT 0, 351 passed, 0 failed (`2386-cli-summary.log`)
- `make rust-check` — EXIT 0 (`rust-check.log`)
- `make prep-pr` — EXIT 0 (`prep-pr-tail.log`)

PR [#2850](https://github.com/bitwisecook/tcl-lsp/pull/2850) into `rust` (head efb33bc1, base 19214ec9; `rust` 709c27f2 adds no change to the touched files). Body: `pr-body.md`.
