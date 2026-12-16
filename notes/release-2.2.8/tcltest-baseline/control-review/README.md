# Native controls from the tcltest PR review

The scripts execute the body recovered by W210 and print its completion result. All 54 executions matched. Loop and switch controls run on all five pinned Tcl releases. The three `try` controls run on 8.6.18, 9.0.5 and 9.1.0, where `try` is available. An unset-variable diagnostic in the table accompanies exit 1. All other rows exit 0. [Native results](results.tsv)


## Diagnostic baseline before the review repairs

For each native control, the commands between the leading `set code [catch {` and its closing `} value]` become the braced `-body` of `::tcltest::test p {} -body {…}`, following `package require tcltest`. The fresh Tcl 8.6 CLI at `1b39ab5` reports false W210 on the loop exits, the selected handler and the braced switch. The actual undefined read in a selected inline switch is silent. The early-break, unselected-handler and rebound-handler controls do warn. All seven focused compiler checks and 16 Tcltest end-to-end checks pass at `f6adb74`. [Before-repair CLI results](product-baseline.tsv) · [Freshness provenance](product-baseline-provenance.json)
