# #2394 — group 8

Base: `rust` f427bca5. Branch `claude/adoring-planck-olsw6e-2394`.
Fresh debug binaries in the worktree (`source scripts/dev/agent-build-env.sh; cargo build -p tcl-cli`).
Interpreters: tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 (`tmp/tcl*/unix/tclsh`).

## Reproduction (before)

Differential runner (scratchpad `bin/optdiff.py`): `tcl opt FILE --profile full --dialect tclX.Y`, then the original
and the rewrite under each pinned tclsh; `(stdout, first stderr line, exit)` compared. Tables: `base-f427bca5-optdiff.txt`.

| program | tclsh 8.4–9.1 | rewrite on base |
| --- | --- | --- |
| `nested.tcl` `set x [string length [return 7]]; return 2` | `7` | `set x 1` → `2` (O129) |
| `setx.tcl` `set x [return 7]` | `7` | folded → `2` |
| `toplevel.tcl` `puts [string length [return 7]]` | `7` | `puts 1` |
| `code.tcl`, `listcode.tcl` `[list [return -code ok 7]]` | `7` | folded (O116) |
| `errcode.tcl` `[string length [return -code error boom]]` under `catch` | `1` / `boom` | folded, `0` |
| `break.tcl` `foreach … {set x [string length [break]]; puts $i}` | `done` | prints `1`, `2` |
| `prior.tcl` `[expr {[set y 0; return 7] + 1}]` | `7` | `2` (O103) |
| `qualified.tcl` `[expr {[::return 7] + 1}]` | `7` | `2` (O103) |

`braced.tcl` and `exact.tcl` matched before and after (controls).

## Cause

Two route folders accept any evaluated outcome as the word's value:

- `const_subst::route_literal` (O129/O116 through `ConstSubstCtx::fold_at_depth`) read `outcome.result` without
  checking `outcome.completion`. A `return`/`break`/`error` route still carries a result (`CompletionOutcome::Code`).
- `LatticeDriver::fold_cmd_subst_routes` required only `!has_stores()`.

`prior` and `qualified` are O103 (the callee's exit read past a statement that leaves); #2390 (PR #2825) fixes them.

## Fix

Both folders now require `outcome.completion.is_normal()`. One test through the product surface:
`rust/tcl-cli/tests/value_transfers_cli.rs::opt_folds_no_substitution_that_leaves_its_script` (six shapes, each
rewrite compared with the original on every pinned tclsh). Red on the base: `red.log` (8.4 printed `7` vs `2`).

## After

`fix-optdiff.txt`: every program matches on 8.4–9.1 except `prior` and `qualified`, which need #2390.

## Gates

See the PR body for exact commands. Suites: `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-compiler --no-fail-fast`
(EXIT 0), then `-p tcl-cli`.

## Restacked on #2390 (2026-12-09)

`returns_from_a_substitution` (the `[return` prefix test in `optimiser/propagation.rs`) is replaced by #2390's
per-statement proof plus these completion checks, so the branch is #2390's head 3c737848 plus one commit, 85ad0e0e
(force-with-lease over the unreviewed 3f682f21; no PR existed). `prior` and `qualified` now match:
`fix-stacked-optdiff.txt` (all 11 MATCH on 8.4–9.1). #2390's 53-program set: `corpus53-stacked-optdiff.txt`, 49 MATCH;
DIFF only C147 ×3 (adj2, o100q3, o100q4) and #2134 ×1 (ret5).

Gates on 85ad0e0e: `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-compiler --no-fail-fast` EXIT 0 (10525 ok),
`TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-cli --no-fail-fast` EXIT 0 (350 ok), `make rust-check` EXIT 0
(`rust-check.log`), `make prep-pr` EXIT 0 (`prep-pr.log`). PR #2839 (`pr-body.md`).
