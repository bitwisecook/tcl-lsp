# Replay of #3727 on merged `rust` f3239f129f

2026-12-30, `tcl diag` of a build of f3239f129f with light optimisation. "Before" is the same check on cd51b4b1a4, the head of #3687.

| Issue | Programs | Right before | Right now | Result |
| --- | --- | --- | --- | --- |
| #3473 | 39 (13 forms on 8.4, 8.6 and 9.0) | 9 | 39 | can be closed |
| #3474 | 11 | 6 | 11 | can be closed |
| #3533 | 2 | 2 | 2 | can be closed, fixed by an earlier merge |
| #3563 | 5 | 1 | 5 | can be closed |
| #3629 | 12 (6 calls, a scalar and an element) | 2 | 12 | can be closed |
| #3095 | 18 | 15 | 18 | can be closed |
| #3724 | 4 | 1 | 2 | stays open: `if {[catch $script err]}` and `catch $script` in a loop still give W210 |
| #3699 | 25 programs, 720 runs of `diag` and `opt` | `walk.tcl` does not end | none hangs, same output each time | can be closed |

- `python3 replay.py TCL` checks the 91 programs in `programs/` against `cases.json`. What each must give comes from the text of its issue. The programs were not run with tclsh again here.
- `endless/` holds five of the 25 programs for #3699, `walk.tcl` is the one in the issue. The other 20 are generated files that are not kept here. Only the command line was run, not the language server.
- Tcllib 2.0: the six lines that #3533 names give no T100, and `http/autoproxy.tcl` 468 (#3563) gives one.
