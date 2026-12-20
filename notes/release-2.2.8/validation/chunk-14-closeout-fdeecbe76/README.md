# Independent closeout replay for C2, C140 and C180

On 20 December 2026, the existing clean `fdeecbe76` build matched all 50 archived diagnostic rows in the CLI and settled LSP: 14 for C2, 24 for C140 and 12 for C180. The matrix used the five manifest Tcl lines, auto selection and the Tcl 8.4 directive control. Exact positions and active diagnostic sets are in the receipts. All 35 benign native runs passed on the five pinned Tcl versions. [Product](product-results.jsonl) [Native](native-results.jsonl) [Native stdin control](native-stdin-control.jsonl) [Provenance](provenance.json)

C2 retains W313 and the Tcl 8.4 T100/W103 controls. For C140, the archived raw results and current replay agree: `eval [list …]` is clear and `eval $x` reports W101 alone. The older README attributes W101 to both. Both stay W105-exempt. C180 retains the expected hook diagnostics and the `apply [list …]` exemption.

The native checks cover statically safe inputs and benign list, catch and apply behavior. This is scope-specific completion evidence. [#3010](https://github.com/bitwisecook/tcl-lsp/issues/3010) remains open for C179.
