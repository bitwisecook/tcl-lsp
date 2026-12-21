# Tcl 8.4 O119 packing baseline

A fresh CLI from `033572f50` rewrites three separate initialisers into `foreach {n d cmd} {9223372036854775807 1 incr} {break}` with only O119 enabled. The computed `$cmd` head remains in the source. Tcl 8.4.20 prints `value=0` for both original fixtures and `value=-8` for both rewrites. This reproduces in the generic and explicit Tcl 8.4 dialects, accounting for all four applicable mismatches. Both forms exit zero and produce no stderr. The result through `source` is empty in both forms. [Exact rows](tcl8.4-regressions.json)

| Reference `033572f50` optimisation flags | Matching release or generic | All profile and release combinations |
| --- | ---: | ---: |
| `--profile off --enable O119` | 16/20 | 50/60 |
| `--profile off` | 20/20 | 60/60 |

The [direct forwarding candidate](../chunk-03-direct-candidate/README.md) leaves O119 in use by default and matches all 100 matching or generic comparisons when it is disabled. The two fixtures and the four emitted rewrites are checked in here. Run the direct candidate’s `replay.py` from a copy beside `repros` with the flags above to reproduce the scope-specific matrix.
