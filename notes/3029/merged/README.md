# #3029 clean merge replay

Merge `5fef6418a5dbaa343c64191c5fb7baa8a9b7028f` was built in a separate clean checkout. Fresh TclVM and standalone runners were compared to Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 using the reported default handler control, the handler variants, idle and wake order, and the shared interpreter-tree control. The ten tree-event comparisons matched exactly. The total is 38/40 exact matches. The two Tcl 8.4 rows match the previously recorded refusals and default delivery with their existing supported-option lists. The freshly built CLI reported zero diagnostics and one suppressed optimiser entry in the diagnostic probe.

[Raw comparisons](replay-pinned.json) [Product hashes](replay-products.sha256) [Fresh CLI probe](replay-cli-diagnostics.log) [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3029#issuecomment-7780615733)
