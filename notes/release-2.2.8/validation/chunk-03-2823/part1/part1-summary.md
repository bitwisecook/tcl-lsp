| case | releases | tclsh (stdin `puts inbound`) | expected T100 | base CLI 1-based | base LSP 0-based | fixed CLI 1-based | fixed LSP 0-based | result |
|---|---|---|---|---|---|---|---|---|
| upvar-exact | 8.4 8.5 8.6 9.0 9.1 | inbound | yes | [()] | [()] | [((5, 10),)] | [((4, 9),)] | 10/10 surface x release cells as expected |
| global-exact | 8.4 8.5 8.6 9.0 9.1 | inbound | yes | [()] | [()] | [((5, 10),)] | [((4, 9),)] | 10/10 surface x release cells as expected |
| root-exact | 8.4 8.5 8.6 9.0 9.1 | inbound | yes | [()] | [()] | [((3, 6),)] | [((2, 5),)] | 10/10 surface x release cells as expected |
| direct-taint-control | 8.4 8.5 8.6 9.0 9.1 | inbound | yes | [((3, 6),)] | [((2, 5),)] | [((3, 6),)] | [((2, 5),)] | 10/10 surface x release cells as expected |
| earlier-read-control | 8.4 8.5 8.6 9.0 9.1 | clean | no | [()] | [()] | [()] | [()] | 10/10 surface x release cells as expected |
| unrelated-cell-control | 8.4 8.5 8.6 9.0 9.1 | clean | no | [()] | [()] | [()] | [()] | 10/10 surface x release cells as expected |
| clean-overwrite-control | 8.4 8.5 8.6 9.0 9.1 | clean | no | [((5, 10),)] | [((4, 9),)] | [((5, 10),)] | [((4, 9),)] | 10/10 surface x release cells as expected (known #3095: warns although clean) |

fixed: 70/70 cells as expected (35 CLI + 35 LSP = 70; clean-overwrite-control counted as expected-to-warn per #3095).
