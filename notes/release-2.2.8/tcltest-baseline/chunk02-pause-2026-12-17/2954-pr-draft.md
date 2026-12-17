Refs #2954.

W210 follows source-order reads within eligible eager words and frozen-loop expressions. It reads a same-frame write before a later substitution and keeps warnings for reads that run before the write or in another frame. The CFG and existence rung use the retained procedure dispatch when applying variable-name roles, including a rebound `incr` and namespace-local `parray`. An existence query inside a frozen loop keeps its query semantics, while a value read there keeps W210. The after-merge global read uses the existing unseen-call policy.

Coverage in this PR is C213, C220, C222, C39 and C198. C33's W211 controls already pass on merged rust. The fresh replay reports one C33 W210 at its enclosing computed-key command. C154 and C155 stay with the W230 owner.

[Five-release native controls](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2954/chunk02-native) · [Product evidence](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2954/chunk02-product)

Both local gates and all 30 smoke tests passed at integrated candidate `838ca484`. It matched all 280 CLI warning names across five profiles, all 56 settled Tcl 8.6 LSP comparisons and all 85 C213 source anchors. There are zero suppressed W210 rows. The nested existence query is clear and its genuine value reads still warn. Those three controls matched 15 pinned Tcl and CLI comparisons and three settled LSP comparisons. [Exact integrated replay and local gates](https://github.com/bitwisecook/tcl-lsp/tree/fe89e7fa/notes/2954/chunk02-product/candidate-838ca484)
