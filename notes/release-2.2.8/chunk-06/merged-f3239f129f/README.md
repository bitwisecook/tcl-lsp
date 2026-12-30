# Replay of chunk 06's issues after PR #3727 merged

`rust` `f3239f129f05740f9325f136f992cd3dc07cc1af`, built from a clean checkout into an empty target directory (`tcl 0.1.0+gf3239f12`).

| Issue | Right before (`e7bc2978d0`) | Right now | Verdict |
|---|---|---|---|
| #3606 variable as the command word | 0 of 8 | 8 of 8 | can be closed |
| #3630 names given to `unset` | 0 of 16 | 16 of 16 | can be closed |
| #3569 one name for two procedures, across files | 2 of 5 | 5 of 5 | can be closed |
| #3649 the same through `namespace import` | 3 of 6 | 6 of 6 | can be closed |
| #3196 form L4, the last open part | 2 of 3 | 3 of 3 | can be closed |
| #3539 the five programs of its table | 0 of 12 | 9 of 12 | the method program is still wrong |

- `replay6.py BINDIR PROBE` holds the programs and runs the 50 cases. `PROBE` is `.claude/skills/tcl-probe/tcl_probe.py`. A rename is applied, and the program has to print the same under tclsh 8.6 and 9.0. A rename that is refused with a reason also counts as right; `REFUSED` marks these two cases.
- `replay6.txt` is the merged build, `before6.txt` is `rust` just before the merge.
- The other forms of #3196 and #3539, and the issues of #3643, are right on this build too: 46 of 46 cases of [`replay.py`](../merged-e7bc2978d0/replay.py).

## What is still wrong

**#3539, methods.** The rename of a method leaves out a call where its word starts with a bracket and goes on after it, and the program stops with `unknown method`. `[my draw]2` and `[$w draw][$w two]` are such words. `[my draw]`, `x[my draw]` and `"a[my draw]"` are right. #3617 lists renames of TclOO methods that miss uses. The other four programs of the table are right: exported and imported names, `proc {helper}`, `eval helper`, and the variable in a reopened namespace.

**A limit beside #3606 and #3630, in neither issue.** The `v` of `upvar 0 v w` is not renamed with the variable, and the rename is not refused.
