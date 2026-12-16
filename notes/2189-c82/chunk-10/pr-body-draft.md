Refs #2189. This addresses C82, C83 and C87.

## #2189 · package bootstrap, registration identity and discovery order

- C82. Both runtimes latch `TCL_PKG_PREFER_LATEST` from the host snapshot when they create an interpreter, including trusted and safe children. Changing the host on an existing interpreter preserves its preference.
- C83. The shared `package ifneeded` index uses the active release's version equality, and keeps registration order and the latest loader. Repinning re-indexes the stored entries through the new parser.
- C87. Tcl 8.4 and 8.5 consider a direct provision by the discovery callback before newly registered loaders. Later releases run a newly eligible loader first. Both runtimes use the same release and selected-loader completion rules for retry and cleanup.

## Verification

- Fail-first branches cover all three findings. Both complete runtime shell parity harnesses passed against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.
- The controls include safe/trusted child preferences, equivalent version spellings over a release re-pin, callback completion priority and the C88 repeated loader failure.

[#2189 candidate receipt](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2189-c82/chunk-10)
