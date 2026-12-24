# Chunk 14 work in progress, 2026-12-24

Programs and results behind PRs #3432, #3442 and #3445. The PR bodies are the `pr*-body.md` files; #3432's and #3442's still name the old heads.

All scripts compare a program under Jim before and after `tcl opt --profile full --dialect jim`. They expect `jimsh` (Jim 0.82) and the `tcl` binary (`jimfix2` in `folds.py`, `ctx.py`) beside them.

| File | What it does | Result |
|---|---|---|
| `bat.py TCL OUT` | 926 whole programs; also reads the CLI and minifier tests of a worktree, path in the script | `bat-base.txt` (`rust`), `bat-fix.txt` (`d2faceed2d`): 4 differ, two are #3272, one a clock, one a stack trace |
| `folds.py` | 17,778 builtin calls valid in Jim | `folds.out` (`d2faceed2d`): 3,296 folded, 0 wrong |
| `sugar.py`, `optj.py`, `jimw.py` | generators of the `$(...)`, optimiser and issue witnesses | the `.txt` files, separated by `%%` |
| `loop.tcl` | Codex's loop finding on #3442 | wrong on `d2faceed2d` (`3` and `2` for `4`), right on `7228b875f7` |
| `ctx.py` | a sample of 252 of the 682 calls whose result differs between Jim and tclsh 8.6, each in 12 contexts | **stopped before the end**: `ctx.out` has no `BAD` line, but no total either, so rerun it on `7228b875f7` |

`folds.py` and `bat.py` ran on `d2faceed2d`, not on `7228b875f7`.

The `lab/` files are the iRules of the `LAB:` list in section 14 of the board.
