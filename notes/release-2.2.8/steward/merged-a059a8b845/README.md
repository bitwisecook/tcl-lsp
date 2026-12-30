# Steward's replay of the issues of PR #3732

Builds: `t7` is the head a0aff9a658, `s7` is 4897fe229e, `r6` is `rust` before the merge (f3239f129f). `rust` a059a8b845 has the tree of the merged head b91d7eb57d, which differs from a0aff9a658 only in two test scripts and their expected results.

- `d7.py`: 174 analyser and optimiser checks. `r6` has 144 wrong, `t7` 7. The 7 are named in the closing comments of their issues.
- `b7.py` with `b7.json`: every Tcl example in the issues, both runtimes against tclsh 8.4 to 9.1. Rows that differ in both builds print times, paths or text on stderr.
- `sp7.py`: the speed issues.
- `r7.py`: own cases for #3519, #3530, #3622, #3000, #3008 and #2998 on a build of eee624fa66 (the same program code), 83 runs per runtime on macOS with tclsh 8.5.19, 8.6.17 and 9.0.5. `tclvm` is right in all 83, v2.2.7's in 50. The standalone runtime differs in 5: it has no `exec`, and it stops at 128 nested evaluations. v2.2.7 has the same bound.
- `3260.tcl`: ensembles, tclsh 8.5.19, 8.6.17 and 9.0.5 against both runtimes. Same output; `tclvm` of v2.2.7 differs.
