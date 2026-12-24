# Chunk 13 working files, 24 December 2026

Work stopped by the maintainer's order. Paths in the scripts are those of the old container; adapt them.

- `t3439/gen.py`, `t3446/gen.py`, `t3425/gen.py`: `gen.py TCL_BINARY VERSION...` generates programs, rewrites each with `tcl opt --profile full` and compares both under tclsh. `STEP=n` takes every n-th program.
- `cases/` with `run.py` (`VM=tclvm`): the 600-run matrix for the `catch`, word and lexer fixes.
- `replay.py TCLVM OUTDIR ISSUE...`: runs the programs in the issue bodies.
- `f7/`: programs of the reviews of #3371 and #3425.
- `comb3.sh`: shorter gates for PR #3448. `g3439.sh`: suites and programs for the #3425 branch. `gates.sh`: `rust-check` and `prep-pr`.
- `close.py`: evidence comments, closing and tracker JSON after a merge.
- `prcomb.md`, `pr3371.md`, `pr3425.md`: PR bodies. The last two are drafts whose gates have not passed.
- `3371-tests-6c3a2f605.log`: the two failures on the #3371 branch (passing lines removed).

Results on `claude/2.2.8-13-3425` (optimiser code of `0c5fc44fa`):

| program set | runs | wrong |
|---|---|---|
| `t3439`, `STEP=2`, 9.0 | 2,088 | 0 |
| `t3425`, `STEP=2`, 8.6 | 2,156 | 0 |
| `t3446`, `STEP=7`, 8.6 | 1,104 | 0 |

Control for `t3446` with older binaries: 1 of 37 wrong (`STEP=211`). A denser control was stopped before it finished.

`array-exists/`: the programs of #3451. On `0c5fc44fa` all print `yes` after `tcl opt` except `24.tcl` (`lmap`), which is still wrong.
