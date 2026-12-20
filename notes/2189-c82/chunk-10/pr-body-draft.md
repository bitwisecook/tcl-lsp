Refs #2189. This addresses C82, C83 and C87.

## #2189 · package bootstrap, registration identity and discovery order

- C82. Both runtimes latch `TCL_PKG_PREFER_LATEST` from the host snapshot when they create an interpreter, including trusted and safe children. Changing the host on an existing interpreter preserves its preference.
- C83. The shared `package ifneeded` index uses the active release's version equality, and keeps registration order and the latest loader. Repinning re-indexes stored entries through the new release parser. The shared core descriptors seed TclOO's built-in loader where Tcl includes it, so TclOO still appears in `package versions` and packages that only use `package provide` have no loader versions.
- C87. Tcl 8.4 and 8.5 consider a direct provision by the discovery callback before newly registered loaders. Later releases run a newly eligible loader first. Both runtimes use the same release and selected-loader completion rules for retry and cleanup.

## Verification

- Fail-first branches cover all three findings. Both runtime shell parity harnesses check the manifest pins from Tcl 8.4.20 through 9.1.0. The independent CLI comparison also uses the issue's Tcl 9.0.4 reference.
- The controls include safe/trusted child preferences, equivalent version spellings over a release re-pin, callback completion priority, TclOO bootstrap loader presence and all three archived C88 retry cases.

[#2189 candidate receipt](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2189-c82/chunk-10)
