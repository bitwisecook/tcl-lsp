# Replay of #3732 on merged `rust` a059a8b845, chunk 18

2026-12-30. `tcl`, `tclvm`, `tcl-lsp-server` and the standalone runtime were built from the merge (development build, `opt-level` 1; the standalone runtime as a release build). Reference: tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The programs are the examples and table rows of each issue and its comments, and controls that must stay silent. For the times, `r6` is `rust` before the merge (f3239f129f) and `r7` is the merge.

Not here: #2998, #3000 and #3653 (chunk 12), #3639 and #3684 (`../13/`), #3640, #3641, #3664, #3665, #3694 and #2978 (`../16/`), and #3650, which needs the Windows build. #3598 to #3601 were closed after #3727.

## Repaired

| Issue | Examples | Result | What is left |
|---|---|---|---|
| #3106 | 4 of 5 | no W210 where the file or its namespace has its own `test`, or its own `unknown` | `3106-5`: a `test` that nothing defines or imports still counts as tcltest's. Intended, chunk 15 adds the sentence to `w210-read-verdict.md` in the next pull requests |
| #3143 | 1 of 2 | W210 on `m(2)` after `regexp {a} a m(1)` | `3143-2`: none for `puts $m` on an array. By design: that is a wrong use, not an unset variable |
| #3147 | 5 of 5 | W210 after every imported tcltest command | nothing |
| #3259 | 2 of 2, 8.4 to 9.1 | both runtimes name the word that was used | nothing |
| #3260 | 3 of 3, 8.4 to 9.1 | both runtimes print what tclsh prints | nothing |
| #3267 | 1 of 1, all rows, 8.4 to 9.1 | same | nothing |
| #3519 | 3 of 3, all 7 rows, 8.4 to 9.1 | same | nothing |
| #3530 | 1 of 3 programs in the standalone runtime, 3 of 3 in `tclvm` | error traces and `tailcall` are right | a method that calls itself 200 levels deep still fails in the standalone runtime (`3530-1`, `3530-3`: "too many nested evaluations"). It stops at about 128 to protect its stack, as in v2.2.7 |
| #3573 | 2 of 2, 8.4 to 9.1 | same as tclsh | nothing |
| #3593 | 2 of 2 | no W210 for a body that goes to `proc`, also when it is stored first | nothing |
| #3615 | shortened, qualified and full words | W210 in the body, folding and highlighting for all three | qualified words are coloured as functions, the other two as keywords |
| #3616 | 14 forms | no W308 on a class built by a loop, a string, a helper or `[self]`; an unknown method is reported | nothing |
| #3620 | 2 of 2, 8.4 to 9.1 | same as tclsh | nothing |
| #3621 | 5 of 5 releases (`results/3621.txt`) | `package require tcltest` gives tclsh's version in `tclvm` | nothing |
| #3622 | 3 of 3, all 8 rows | same as tclsh in both runtimes | nothing |
| #3628 | A, B, the `source` that can't be placed, and the control | no false E002 or E003, W210 is back. Two plain files keep their E003, as #1331 asks | nothing |
| #3634 | 4 of 4, both runtimes | same as tclsh | `3634-2` differs on 8.4 and 8.5 only because tclsh's step trace shows its auto-loader there |
| #3635 | 1 of 1, 8.4 to 9.1 | same as tclsh | nothing |
| #3645 | measured (`results/times.txt`) | the first error takes 0.3 ms, 36 ms before | nothing |
| #3647 | 1 of 1, 8.4 to 9.1 | same as tclsh in both runtimes | nothing |
| #3651 | 1 of 1 | no W210 | nothing |
| #3657 | both shapes, measured | 24 nested levels take 0.2 s in `diag` and `opt`, over 100 s before. 1,000 procedures 2.0 s (18.8 before), 4,000 10.8 s (over 100) | nothing |
| #3663 | 2 of 2, and controls | no W210 for `$errorInfo` or `$errorCode` after a caught error | nothing |
| #3671 | 4 calls of the issue and 2 wrong ones | right | I did not compare all 169 entries |
| #3681 | 5 of 5 | same output after `opt` and `minify` on 8.6 and 9.0 | nothing |
| #3683 | 2 of 2 | no panic, E202 on the brace | nothing |
| #3685 | 3 of 3, 8.4 to 9.1 | same as tclsh, `global ga(k)` on 8.4 included | nothing |
| #3691 | 6 of 6 | same output after `opt` and `minify` on 8.6 and 9.0 | nothing |

## Better, but not finished

| Issue | Result | What is left |
|---|---|---|
| #3625 | `tclvm` sources `tcltest.tcl` in 0.72 s in this build, 1.49 s before, and `init.tcl` in 3 ms, 257 ms before | it is twice as fast, but far from the 34 ms of a whole tclsh process. Whether that is enough to close it is the steward's decision |
| #3673 | the first three examples have their W210, the false one is gone | the plain form, `if {[catch {open /nx; set x 1}]} {puts bad}; puts $x` (`3673-n7`), and the same around `uplevel #0` (`3673-n4`) |
| #3677 | the false reports and the lost warning of the first list are repaired | three missed reads (`3677-n7`, `n8`, `n10`), and a false W210 on `time {time {set y 1}}; list $y` (`n12`) |
| #2551 | an unknown command or subcommand is reported in a script run by `uplevel 1`, `eval`, `catch` or `uplevel #0` | no W210 where a script that runs in the procedure's own frame reads the caller's variable (`2551-n6`), and nothing for `close $f sideways` (`2551-n9`) |
| #3008 | 8 of 11 programs are right in the standalone runtime and 7 in `tclvm`: files and lines in child interpreters, `uplevel` and coroutines are right | `info frame 0` in `eval` of a script passed into a lambda (`f2`, `tclvm` only); a method defined through an alias of `oo::define` (`f4`, `g3`); a line number after a backslash-newline (`f5`) |

#3093 and #3126 are not in #3732's text as repaired. They stay open: `3093-1` and `3126-12` still miss their W210.

## Beside the issues

`3593-3` and `3593-5`: no W210 for an unset variable in a script that the procedure `run` hands to `uplevel 1`. v2.2.7 is silent too.

Nothing of my whole list is worse than on `rust` before the merge: warnings, `opt`, `minify`, the formatter, both runtimes and the editor.

## Files

- `warnings/ISSUE.txt` with `check_warnings.py`, `runtimes/` with `check_runtimes.py`, `rewrites/` with `check_rewrites.py`, `workspace/` (#3628, one folder per example), `editor/` (#3615), `times/`.
- `results/`: the output. A line with `BAD` is a form named above.

    for f in warnings/*.txt; do python3 check_warnings.py PATH/tcl $f; done
    python3 check_runtimes.py PATH/tclvm PATH/run_script runtimes/*.tcl
    python3 check_rewrites.py PATH/tcl rewrites/*.tcl

The scripts find `tclsh8.4` to `tclsh9.1` on `PATH`. `editor/` needs `LSP_CLIENT`, the path of `.claude/skills/lsp-client`.
