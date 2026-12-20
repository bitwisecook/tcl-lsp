# C240 TclOO receiver diagnostics

The chunk 06 baseline is `294af8a9d6db35e4033171b8db935f4b7c9775ea`.
A fresh `tcl diag` reports W123 at line 7, column 5 (1-based) on
the [original fixture](../repros/path-only-tcloo-receiver.tcl) with
Tcl 8.6, 9.0 and 9.1 profiles. Settled LSP diagnostics also report
it at line 6, column 4 (0-based). The qualified control stays clear.
Hover at 6:9 and 7:17 resolves `::K::alpha`, and completions at both
suggest `alpha`. See [product output](baseline-294af8a9d.json).

The native replay checked all 35 rows with checked-in toolchain pins
8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, installed using `make
ensure-tcl-deps`. On the three TclOO releases, both original calls
return `hit`. Clearing the path, calling before creation, using the
name after a move, and relying on an uncalled factory all produce
`invalid command name "obj"`. Calling the moved or recreated
receiver returns `hit`. Tcl 8.4 and 8.5 reject `oo::class`.
See [native output](pinned-native.json).

## Candidate lifetime controls

The fail-first CLI tests on `26156cde2` observe the extra W123 before
the path is cleared and after both valid object creations. On the first
candidate, the original and the move/recreation control pass. Additional
fail-first tests on `24f1b44cf` show that the creation fact needs to
distinguish caught constructor failure and class destruction, and that
a moved local procedure has vacated the slot before namespace-path
dispatch. The receiver proof also still needs to see namespace deletion
(Q06.1 on the coordination board). The supporting Tcl pins matched
12 of 12 [additional native outcomes](review-native.json) from the
[traced scripts](repros/).
