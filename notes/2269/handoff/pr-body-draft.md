Refs #2269 and #2275.

## #2269 and #2275 · exact interpreter alias tokens

Store an alias under its exact registration token and associate it with the command generation in its source interpreter. Rename and visibility changes keep the registration. Deletion retires the captured generation, including when a delete trace moves or replaces the command. Tcl 8.4 retires a previous alias that used the requested token. Tcl 8.5 and later preserve it and prepend namespace separators to the new token.

Both runtimes expose `child alias` and `child aliases` through the same token owner used by `interp alias`. The controls cover child creation, describe, list, rename, delete, re-entry and qualified names. The standalone child-to-parent dispatch continues to use its existing immediate-parent target model.

## Verification

- Both original problems reproduced with fresh runtimes. The archived TclVM controls and shared release parity vectors failed before their respective fixes.
- Both runtimes match the shared file and stdin vectors on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, including the Tcl 8.4 name reuse during a delete trace and Tcl 8.5–9.1 retained registration tokens.

[Alias registration and child alias evidence](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2269)

Complete the pending alias-order test update, both local gates and the final product matrix before using this draft. [Handoff verification](../README.md#handoff-verification)
