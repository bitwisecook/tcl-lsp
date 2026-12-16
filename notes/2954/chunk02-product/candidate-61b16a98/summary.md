# #2954 product diagnostic replay

Product revision `61b16a988e19d92a64ac3d6822e71a3d3f8f2a7a`. The CLI scope is tcl8.6, tcl8.4, tcl8.5, tcl9.0, tcl9.1. The settled LSP scope is tcl8.6.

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

All 280 scoped CLI rows have the expected warning names across five Tcl profiles. All 56 settled Tcl 8.6 LSP comparisons agree with CLI. There are no suppressed W210 diagnostics. All 85 C213 rows match the expected anchors. The C33 `a1` probe identifies the expected read at its enclosing computed-key command. Its W211 store control stays clear. [Binary hashes](binary-sha256.txt)
