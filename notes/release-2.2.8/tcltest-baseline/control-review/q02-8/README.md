# Scoped Tcltest review controls

The unbraced literal regression failed first at `880c897e`. Exact `525d1260` passes the literal condition case and reproduces the other four false warnings and the execution-trace missed warning. The 16 bounded checks pass at `122495c2`. The traced-continue check remains pending on that revision.

The W210 projection preserves before-write reads and consumes the registry's conditional-binder, opaque-write and variable-alias facts. Where it lacks the dictionary key or remote cell proof, it defers the post-binding verdict. The loop repair applies the existing existence fact to the skipped-entry route and preserves reachable breaks. A00.16 defers broader loop exit and cross-frame alias proofs.

The additional prior-host fixture installs a trace in one test and reaches a missing-variable read after the trace returns break in the next test. All ten native fixture/profile cells pass across the five pinned releases.

The earlier-test trace regression also failed at `06322b09` with no W210 on the reachable read. The revised compiler controls use an inline `apply` callback to exercise the selected-script trace latch and multiple-host guard. The inline forms pass all 12 Tcltest comparisons on Tcl 8.5.19 through 9.1.0. The named-procedure forms above also cover Tcl 8.4.20. Exact `a44b0c47` passes all 18 focused compiler checks. [Prior-test fail-first output](prior-host-trace/fail-first.log) · [Inline native controls](inline-trace) · [Passing compiler output](trace-guard-a44b0c47.log)
