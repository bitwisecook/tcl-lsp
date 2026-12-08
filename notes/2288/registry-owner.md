# W105 additive callback ownership

Luna confirmed that the existing leading-plus exemption applies to every script body role. `bind` declares its body position and callback timing in the registry. No existing descriptor declares that this argument may start with `+` to append a script. The timing resolver answers when evaluation happens, so the syntax belongs to a separate per-position registry declaration resolved through the command surface.

Resolve the metadata only for body words starting with `+` in the existing W105 path. Ordinary body words need no extra registry lookup or allocation. The script form still uses the lexer owner's word decomposition. Tcl `eval` and F5 `when` do not declare the modifier. Preserve the valid Tcl Tk bind form, an ordinary single-command builder and quoted or composite unsafe eval controls. Keep the SpecTcl surface and reference docs in parity if a field is added.

The historical bind input is clean in fresh CLI and settled LSP, and the Tk example runs both handlers and removes the object. The unsafe eval control errors under Tcl 8.6 and 9.0 and the existing CLI evidence lacks W105. Current executable checks and the owner patch are pending. See C13 and the existing Tk receipts.
