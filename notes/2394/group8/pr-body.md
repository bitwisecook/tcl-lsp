## Summary

Closes #2394.

The optimiser folded a command substitution whose command leaves the script it runs in. Some examples:

- `proc p {} {set x [string length [return 7]]; return 2}; puts [p]` became `set x 1; return 2`. tclsh 8.4–9.1 print `7`; the rewrite printed `2`.
- `set x [list [return -code ok 7]]` folded through O116 in the same way.
- `foreach i {1 2} {set x [string length [break]]; puts $i}` became a loop that prints `1` and `2`. tclsh prints nothing from the loop.
- `[string length [return -code error boom]]` under `catch` folded to a value, so `catch` returned `0` instead of `1`.

A command route that runs `return`, `break`, `continue` or `return -code …` still carries a result: `CompletionOutcome::Code` keeps it. Two route folders read that result as the word's value without looking at the completion:

- `const_subst::route_literal`, used by O129/O116 through `ConstSubstCtx::fold_at_depth`;
- `LatticeDriver::fold_cmd_subst_routes`, the lattice's fold of a nested invocation in value position.

Both now fold only an outcome whose completion is normal (`CompletionOutcome::is_normal`).

`[expr {[set y 0; return 7] + 1}]` and `[expr {[::return 7] + 1}]` from the issue go through O103 rather than a route. O103 guarded them with `returns_from_a_substitution`, which tests the body text for a `[return` prefix. Both programs got past that test. With #2390's per-statement proof (#2825), a statement whose substitution leaves the procedure is never proved to complete, so O103 reads no exit after it, however the `return` is spelled or preceded. This change removes the prefix test.

**Stacked on #2825.** This branch is #2390's head plus one commit. Until #2825 merges, this PR's diff also shows #2390's commit. Without #2390, removing the prefix test would let O103 fold `set x [string length [return 7]]` again.

## Validation

- Regression, through the product surface `tcl opt` with tclsh 8.4–9.1: `rust/tcl-cli/tests/value_transfers_cli.rs::opt_folds_no_substitution_that_leaves_its_script`. It covers eight shapes: nested `return` in `set` and `puts`, a whole-word `[return 7]`, `return -code ok`, `return -code error` under `catch`, `break` in a loop, `[::return 7]`, and `[set y 0; return 7]`. It is red on `rust`: under tclsh 8.4 the rewrite printed `2` where the original printed `7`.
- Differential runs of the issue's programs and controls (11 programs), each rewrite compared with the original under tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 (stdout, first stderr line, exit status). On `rust` f427bca5, 9 differ. With this change, all 11 match on every release.
- #2390's 53-program differential set on this head: 49 match. The four that differ are owned elsewhere: three by the O100 quoted-argument seed (#2386's branch) and one by #2134.
- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-cli --test value_transfers_cli` (targeted) and `cargo test -p tcl-compiler --lib -- optimiser::` (435 passed).
- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-compiler --no-fail-fast`
- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-cli --no-fail-fast`
- `make rust-check`
- `make prep-pr`

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [ ] Did this change alter a compiler fact contract? No: the route folders now follow the existing `CompletionOutcome` contract.
- [ ] If yes, I updated the owning design doc under `docs/design/compiler/` or
      `docs/design/contracts/`.
- [x] If I added or changed a diagnostic or optimisation code, I updated its
      page under `docs/kcs/codes/` and linked it from `docs/kcs/codes/README.md`. (O129 safety conditions; already linked)
- [ ] If I added a design doc, I linked it from `docs/design/README.md`. (No new doc.)

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3HJ9ATqUKVm2wX2mTo
