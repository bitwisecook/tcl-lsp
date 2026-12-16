# Native controls from the tcltest PR review

The scripts execute the body recovered by W210 and print its completion result. All 54 executions matched. Loop and switch controls run on all five pinned Tcl releases. The three `try` controls run on 8.6.18, 9.0.5 and 9.1.0, where `try` is available. An unset-variable diagnostic in the table accompanies exit 1. All other rows exit 0. [Native results](results.tsv)


## Diagnostic baseline before the review repairs

For each native control, the commands between the leading `set code [catch {` and its closing `} value]` become the braced `-body` of `::tcltest::test p {} -body {…}`, following `package require tcltest`. The fresh Tcl 8.6 CLI at `1b39ab5` reports false W210 on the loop exits, the selected handler and the braced switch. The actual undefined read in a selected inline switch is silent. The early-break, unselected-handler and rebound-handler controls do warn. All seven focused compiler checks and 16 Tcltest end-to-end checks pass at `f6adb74`. [Before-repair CLI results](product-baseline.tsv) · [Freshness provenance](product-baseline-provenance.json)


At `f6adb74`, fresh settled LSP emitted W210 at 2:69 and 3:61 on the definite-entry loop and the concatenated caller script. Every pinned Tcl interpreter produced `1` for both bodies, with a normal exit. These give the fail-first witnesses for the final two review threads. [Fixture](loop-and-concat-lsp.tcl) · [Settled LSP receipt](loop-and-concat-lsp-red.json) · [Native results](loop-and-concat-native.tsv)

At `19a036f8f0927497c1f0491e3fb0297e3c7d77ba` all eight focused
compiler cases passed. A fresh settled LSP replay of the two final
review fixtures reports zero diagnostics. The product came from an
immutable tracked checkout of the same revision. The copied binary
bytes and modification times were retained and compared with the
build outputs. The freshness check stayed enabled.

[Fresh settled LSP result](loop-and-concat-lsp-green.json) ·
[Product binary hashes](loop-and-concat-candidate-binaries.txt)
