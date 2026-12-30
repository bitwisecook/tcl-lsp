# Steward's replay of the issues of PR #3727

`rust` `f3239f129f05740f9325f136f992cd3dc07cc1af` (`r6`), built on its own, against `rust` before the merge (`p5`, e7bc2978d0).

- `diag.py` has 115 `tcl diag` cases from the issues, with controls that must stay silent or must keep their warning. `r6`: 115 right. `p5`: 39 right. v2.2.7 was run on the first version of the cases, before three of them were corrected: 47 of 115 right.
- `editor.py` has 27 cases for rename, references, completion, `tcl opt` and the endless analysis of #3699. A renamed or optimised program has to print the same in tclsh 8.6. `r6`: 26 pass. `p5`: 1 passes.
- The one that does not pass is a wrong expectation of the script, not a fault. It wants `set x [expr {1 + 2}]` folded in a test body. `tcl opt` writes `return 3` there, as in the procedure of #3548, and keeps the `set`, because a test body shares its frame with the file.

`output.txt` holds the output for `r6` and the diagnostics of `p5`. The scripts name the builds as `BIN/tcl-NAME`; `editor.py` also needs the `lsp` module of the program sets on `claude/steward-program-sets`.
