Verified the compiled `return [incr …]` fix from #3063 on a clean build of merged `rust` at `8fd3a91910e491555a81da4e7985c765c16b0ff7`.

All 20 TclVM comparisons matched pinned Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 in stdout, stderr, exit status, and the reported `source` result. The reported scalar and array-element returns both produced `41`. The additional control evaluated the target and increment amount once each in that order. Fresh disassembly shows the two computed targets use `incrStkImm` on every profile. The CLI diagnostic probe passed with `--require-fresh --show-suppressed` on all five profiles.

The optimiser half merged in #3047 and its clean 75/75 replay was recorded separately. Both C217 halves have now been replayed on merged `rust`. [TclVM fixtures and receipts](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2952/chunk13)
