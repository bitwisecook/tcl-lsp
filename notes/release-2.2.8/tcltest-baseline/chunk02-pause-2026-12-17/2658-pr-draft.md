Refs #2658 (C3).

W210 can now prove a read after a same-frame scalar alias write within one eager substitution host. The proof observes original source words during the existing substitution recovery. It accounts for earlier reads, by-name operands, the setter's own argument reads, and the host's remaining operands. It consumes the existing typed command, variable-cell and trace facts and applies only to W210.

The original safe program prints `7 7` and stays clear. Reverse-order reads still warn at 3:16. The controls retain warnings for earlier getters, mixed reads, other frames, protected bodies, rebounds, variable-write traces and nested or aliased trace registrations. The two supplemental computed-setter fixtures stay silent on both the baseline and candidate.

Pinned Tcl replays cover 95 cases across five releases. Fresh CLI and settled LSP agree on 38 comparisons on Tcl 8.6 and 9.0 profiles. The structural observer checks covered the source positions and one segmentation per bracket interior.

[Exact native witnesses and traces](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2658/chunk02-native) · [Fresh product comparisons and timings](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2658/chunk02-product)

The integrated `d2207609` candidate passed both local gates and all 30 smoke tests. The exact fresh product run repeats all 38 paired comparisons with zero suppressed W210. [Exact integrated gate and replay receipts](https://github.com/bitwisecook/tcl-lsp/tree/4e1df907/notes/2658/chunk02-product/candidate-d2207609)
