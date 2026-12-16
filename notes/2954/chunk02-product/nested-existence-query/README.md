# Nested existence queries in eager words

The nested command `puts [list [info exists missing]]` prints 0 and the procedure returns normally on all five pinned Tcl releases. The fresh Tcl 8.6 product at `19a036f` reports W210 for the queried name at CLI 2:5. This reproduces the diagnostic without C10 or a caller-frame helper. [Exact native fixture](control.tcl) · [Fresh baseline product](exact-19a036f.json)

A C10 instrumentation witness exposes the same diagnostic after a precise caller-frame summary. The separate actual value-read regression preserves W210 for `puts [list $missing]`. The #2954 integrated candidate checks both forms before any new production repair. [Instrumented C10 result](../../../2960/chunk02-product/candidate-e44f76bc/extra-nested-existence-query.json)

At integrated `cf37547a`, the other seven CLI groups pass and the nested-query regression fails on Tcl 8.4. The exact, fresh CLI emits W210 at 2:5 for the existence query and at 2:16 for the actual read. All five native shells exit 1 with the expected error on the actual read. The repair at `7f2eb9be` includes registry-resolved existence predicates in the existing ordered eager projection. [Fresh fail-first product](exact-cf37547a-red.json) · [Compiler test output](integrated-fail-first.log) · [Native actual-read control](paired-native)

All eight integrated CLI groups passed at `7f2eb9be`. The nested query stays clear, the standalone value read warns at 2:16, and a real read following the query in the same eager word warns at 2:38. The checks cover all five Tcl profiles. [Passing product test group](integrated-7f2eb9be.log)
