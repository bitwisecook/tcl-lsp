# Direct forwarding and nested rename triage

This clean `fcdd6e7e4` baseline replay uses the same fresh CLI and five pinned Tcl interpreters as the [O100 baseline](../chunk-03-baseline/README.md). All comparisons include direct execution and the outcome through `source`.

| Fixture group | Generic or matching profile | All profiles | Findings |
| --- | ---: | ---: | --- |
| Direct rename, computed head and plain `incr` | 20/30 | 60/90 | Renamed direct `plus n $d` changes on Tcl 9.0.5 and 9.1.0. Computed `$cmd n $d` changes on those pins and on 8.4.20. Plain `incr n $d` agrees on all pins. |
| Computed head only | 4/10 | 12/30 | `$cmd n 1` changes on the same three pins. Forwarding the head alone activates compiled dispatch. |
| Nested namespace rename | 0/10 | 0/30 | The full rewrite loses the stored input to `[plus n $d]` and forwards the original `n` into the following `puts`. This includes all five pins. |

The [implicit amount fixture](repros/renamed-implicit-amount.tcl) isolates the stale read. With `n = 41`, the original prints `42` twice, while the rewrite prints `42` then `41` in all 30 rows. The symptom persists without an amount operand and is independent of immediate dispatch selection.

The [chunk 04 receipt](../chunk-04/README.md) isolates the O100 interpolation variant and gives the original nested witness. This receipt records the direct and liveness observations for Q03.14.

The focused CLI regression is red on test-only commit `4047173d4`. The first pin sees `42` then `41` after rewriting the namespace-local renamed call. Existing #2050 controls for assignment, call and braced expression hosts all pass, including 30 matching or generic and 90 full-profile comparisons.

The separate direct-forwarding regression is red on `adff1b5e7`, based on the merged #3222 fix `3d8c5262f`. With only O102 enabled, Tcl 8.4.20 prints `0` for `$cmd n $d` and `-8` after forwarding the command head and amount. This failure survives the interpolation fix.
