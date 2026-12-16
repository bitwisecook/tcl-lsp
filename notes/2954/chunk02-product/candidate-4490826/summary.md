# #2954 product diagnostic replay

Product revision `449082603c10d66f6c39ccbfe7edf4c0daead2b4`. The CLI scope is tcl8.6, tcl8.4, tcl8.5, tcl9.0, tcl9.1. The settled LSP scope is tcl8.6.

CLI source positions are 1-based. LSP source positions are 0-based. Both count UTF-16 code units. Parity compares visible W210 and, for the C33 and C198 store controls, the focussed W211 rows. The reported source-anchor comparisons apply to the reads with an explicit expected position in the matrix. [Case and profile matrix](results.tsv) · [Product provenance](provenance.json)

| Finding | Fresh CLI comparisons | Fresh paired comparisons | Focused CLI/LSP differences | W210 name gaps, CLI/LSP | W210 anchor gaps, CLI/LSP | W211 name gaps, CLI/LSP |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| C213 | 85/85 | 17/17 | 0 | 0/0 | 0/0 | 0/0 |
| C220 | 15/15 | 3/3 | 0 | 0/0 | 0/0 | 0/0 |
| C222 | 20/20 | 4/4 | 0 | 0/0 | 0/0 | 0/0 |
| C33 | 55/55 | 11/11 | 0 | 0/0 | 5/1 | 0/0 |
| C39 | 65/65 | 13/13 | 0 | 0/0 | 0/0 | 0/0 |
| C198 | 40/40 | 8/8 | 0 | 0/0 | 0/0 | 0/0 |

## Diagnostic or source-anchor gaps

| Case | Tcl profiles | Expected W210 and 1-based anchor | CLI W210, 1-based | LSP W210, 0-based | Expected focussed W211 | CLI focussed W211, 1-based | LSP focussed W211, 0-based |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C33/a1.tcl | tcl8.6 | a 1:31 | a 1:15 | a 0:14 | ∅ | ∅ | ∅ |
| C33/a1.tcl | tcl8.4, tcl8.5, tcl9.0, tcl9.1 | a 1:31 | a 1:15 | pending | ∅ | ∅ | pending |

C33/a3 reports the correct `a` on the outer `set` at CLI 1:12 and settled LSP 0:11. The nested by-name read of `a` starts at CLI 1:38. The matrix leaves the expected anchor unspecified for this nested by-name read.

The C220 explicit-target fixture reports W210 at CLI 2:6 and settled LSP 1:5 as expected. Both surfaces also report the separate W212 warning on the rebound `incr` argument. No CLI W210 rows were suppressed in this matrix.

A CPU-starved LSP run timed out on C213/s1. A fresh retry at normal scheduling priority settled successfully. The recorded result uses the successful retry.
