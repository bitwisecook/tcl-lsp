# Nested existence queries in eager words

The nested command `puts [list [info exists missing]]` prints 0 and the procedure returns normally on all five pinned Tcl releases. The fresh Tcl 8.6 product at `19a036f` reports W210 for the queried name at CLI 2:5. This reproduces the diagnostic without C10 or a caller-frame helper. [Exact native fixture](control.tcl) · [Fresh baseline product](exact-19a036f.json)

A C10 instrumentation witness exposes the same diagnostic after a precise caller-frame summary. The separate actual value-read regression preserves W210 for `puts [list $missing]`. The #2954 integrated candidate checks both forms before any new production repair. [Instrumented C10 result](../../../2960/chunk02-product/candidate-e44f76bc/extra-nested-existence-query.json)
