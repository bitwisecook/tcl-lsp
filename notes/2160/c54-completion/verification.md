# Completion through command substitutions

The 08:30 TclVM binary was invoked with `--tcl-version` and the corresponding pinned C Tcl with the same file. The binary checksum is recorded here. The binary comes from the in-progress #2291 checkout, and the current sources include a later test-only edit. Treat these as existing-binary receipts.

All C releases from 8.4 to 9.1 exit zero and write no stderr. Direct `set` and `list` command substitutions preserve completion codes 3 and 4. TclVM reports success with an empty substitution value. Mixed words, an eval-mediated break and a nested catch agree. The isolated loop prints `1 3` in C Tcl and `1 2 3 4` in TclVM. The separate caught-in-loop program shows both dropped completion codes even when statement output is collected.

The compatible test draft uses two-argument `catch`, accepted in all five releases. Tcl 8.4 rejects the three-argument form. The default native CLI launches with `--tcl-version` and a file path. The patch applies but is unrun.

The source owner to inspect is inline bytecode command-substitution completion. The current targetless list specialization asserts a literal fallback in `cmd_subst.rs` around line 3168. The `set` case proves that list specialisation alone cannot fix this. The VM's runtime substitution owner already preserves completion codes. Keep ordinary inlined substitutions on their existing path and avoid reevaluating or reparsing other commands.
