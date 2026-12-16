# #2984 pinned try validation

The scope is C89 before P51. Chunk 13 forked `codex/2.2.8-13-2984` from
`3cc1251deedde14edd4d6719ba40f47940fcc28e`. Test commit `f780b0b83`
adapts the archived tests to current source and fixes the extra backslash
in the nested malformed literal fixture. It covers both TclVM compiler
paths and the standalone runtime.

Tcl 8.4.20 and 8.5.19 report `invalid command name "try"`. Tcl 8.6.18, 9.0.5
and 9.1.0 produce identical output on the validation and finally controls.
Malformed binding lists in `on` and `trap` produce `TCL VALUE LIST BRACE`,
including for a handler that cannot match. Neither the body nor `finally`
executes, even when `finally` would fail. On a valid handler, successful
`finally` preserves the body failure. Failing `finally` overrides it and
preserves the original error in `-during`.

For one clause, Tcl checks the completion code or trap pattern before
the variable list. An earlier malformed variable list wins over a later
invalid keyword, later malformed pattern or terminal `-`. A valid list
may have zero, one, two or three elements and only the first two are bound.
The 14 native runs exit 0 with empty stderr. [Replay](replay.txt)

Fresh TclVM `f780b0b83` reproduced the body side effect and subsequent
missing-variable error. Both product regressions failed before the patch.
TclVM `b7b258ab3` matches the native exit status, stdout and stderr for
the eleven release-availability, finally and reported-case comparisons. In
three additional validation-order comparisons, the ordering and sentinels
match. Four existing diagnostic error codes for handler keywords, completion
selectors, trap prefixes and terminal fallthrough still report `NONE`.
[Baseline](2984-vm-baseline.txt) · [Candidate](2984-vm-candidate.txt)

The TclVM control suite passed 112 tests after the plain test compiler gained
the procedure-body method. The standalone runtime `cmd_error::tests` suite
passed 13 tests. This is C89 candidate evidence. P51 measurement and clean
merge replay are still pending.
