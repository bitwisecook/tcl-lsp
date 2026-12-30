# Replay of #3727 on merged `rust` f3239f129f, chunk 18

2026-12-30. `tcl`, `tclvm`, `tcl-lsp-server` and the standalone runtime were built from the merge (development build, `opt-level` 1). Reference: tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The programs are the examples and table rows of each issue and its comments, and controls that must stay silent. #3551, #3607 and #3724 are in `../chunk-05/`. The taint issues are chunk 04's.

| Issue | Examples | Result | Verdict |
|---|---|---|---|
| #3171 | 8 of 8 | W230 where tclsh says the index is out of range | fixed |
| #3250, #3251 | 4 of 4 each | W210 in every form | fixed |
| #3284 | 3 of 3 | W210 where the variable is unset, silent where tclsh runs | fixed |
| #3404 | 4 of 4 | W210 in every form, also in a procedure | fixed |
| #3548 | 2 of 2 | T100 in a test body, and `tcl opt` rewrites it as in a procedure | fixed, with the limits #3727 names |
| #3564 | 3 of 3 | right | fixed |
| #3574 | W210 in 3 of 3, W213 in 0 of 1 | W210 is back in every form, which is all that "Expected" asks for. The W213 on `catch {unset f}` in the issue's table is still missing. v2.2.7 gives it, and so did a1952c9506, an earlier head of #3727 | W210 fixed, W213 not |
| #3575 | 8 of 8 | W210 on the variable that fails first | fixed |
| #3590 | 7 of 7 | W210 in every form, silent for a definition inside `catch` | fixed |
| #3592 | 12 of 12 programs | same output after `minify`, `minify --compact`, `--aggressive`, `--isolated`, `opt` and `opt --profile full` on 8.6 and 9.0 | its examples are fixed. #3727 names limits |
| #3593 | 1 of 2 | right where the body goes straight to `proc`. False W210 where the body is stored first (`3593-2`) | stays open |
| #3598 | 5 of 5 | right | fixed |
| #3599 | 4 of 4 | a hint with "(expected: …)" in the test, still an error outside | fixed |
| #3600 | 4 of 4 | completion, signature help, references and rename right, no false W210 | fixed |
| #3601 | 3 of 3 | reports, highlighting and rename work in the one-word form | fixed |
| #3602 | 2 of 2 | right | fixed |
| #3609 | 5 of 5 | no report from 8.5 on. 8.4 gets W149 in place of E003 | fixed |
| #3610 | 37 of 37 | right | fixed |
| #3611 | 10 of 10 | right | fixed |
| #3612 | 48 of 48 | right | fixed |
| #3613 | 3 of 3 | right | fixed |
| #3614 | 5 of 5 | right | fixed |
| #3623 | 9 of 9 | right | fixed |
| #3656 | 1 of 1, and a control | silent where the program prints 5 | fixed |
| #3682 | 4 of 4, and a control | the error stays after `opt` and `minify --aggressive` on 8.6 and 9.0 | fixed |
| #3539 | 4 of the 5 programs in its table | renaming a method leaves `my draw` and `$w draw`, so the program breaks (`3539-4`) | stays open |
| #3093 | 9 of 10 | no W210 for `array set a {k 1}; unset a(k); array set a {other 2}; list $a(k)` (`3093-1`) | stays open |
| #3608 | 0 of 4 | W140 stays silent, an accepted limit | stays open |

The runtime programs of my whole list (every release, `tclvm` and the standalone runtime) and the editor programs give nothing worse than `rust` e7bc2978d0 and a1952c9506.

## Beside the issues

Lines marked `BAD` in `results/warnings.txt` that no verdict above counts:

- `3590-9`: `catch {uplevel #0 {set x 1}}; puts $x` has a false W210. v2.2.7 has it too.
- `3593-3`, `3593-5`: no W210 for an unset variable in a script that the procedure `run` hands to `uplevel 1`, where `run` has other parameters. v2.2.7 is silent too.

## Files

- `warnings/ISSUE.txt`, `check_warnings.py`: programs with the expected codes, and the check. `results/warnings.txt` has the output, with tclsh's answer on each line.
- `rewrites/`, `check_rewrites.py`: programs for #3592 and #3682, compared before and after each rewrite.
- `editor/`: rename for #3539, and the tcltest features for #3600 and #3601. Set `LSP_CLIENT` to `.claude/skills/lsp-client`, and pass the path of `tcl-lsp-server`.

    for f in warnings/*.txt; do python3 check_warnings.py PATH/tcl $f; done
    python3 check_rewrites.py PATH/tcl rewrites/*.tcl

The scripts find `tclsh8.4` to `tclsh9.1` on `PATH`.
