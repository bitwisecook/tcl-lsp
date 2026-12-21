# Linked variable cells on merged rust

PR #3213 merged at `35d94bd546d12023b53b0e4f54fdda9d1dfef6e6` with
`033572f50` and `ff250cafe` as its parents. Its tree matches the exact
head reviewed and tested by both local gates and all eight required CI
checks. [Eligible-base receipt](../synced-ff250cafe/README.md) ·
[Required checks](required-ci.tsv) · [Exact review](https://github.com/bitwisecook/tcl-lsp/pull/3213#issuecomment-7885985026)

TclVM, standalone, CLI and LSP products were built from the detached
actual merge in an empty, isolated Cargo target. Both runtimes matched
all 32 linked-variable comparisons across eight Tcl releases and
all 16 TclOO projection comparisons in Tcl 9. All five fresh CLI
profiles reproduced the published head’s fixture diagnostics and their
native oracles completed successfully. The fresh alias LSP probe settled
with zero diagnostics. [Linked variables](linked.json) · [TclOO](tcloo.json) ·
[CLI](cli.json) · [LSP](lsp.json) · [Build and replay](replay.log) ·
[Product digests](products.sha256)

This verifies C150, C151, C169, C190 and C232. C268 remains tracked
separately in [#3077](https://github.com/bitwisecook/tcl-lsp/issues/3077).
Use the [independent replay commands](../README.md#independent-replay)
from the actual merge checkout.

The steward independently accepted this merge under A00.67 after
checking the raw product and CLI/LSP receipts with an independent reviewer
and repeating 14 manifest-pinned native entry-mode controls. [Steward acceptance](https://github.com/bitwisecook/tcl-lsp/blob/5b3fc6410/WHITEBOARD.md#00-release-steward)
