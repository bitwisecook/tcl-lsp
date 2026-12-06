# #2177 string replace

Independent checkout at origin/rust 80123000f, branch
codex/2177-string-replace. Apply test-first.patch, then fix.patch, or use
candidate.patch for both. The tests use the shared TclVM runtime oracle
harness. No source was changed in the main checkout.

red.tcl was run serially against pinned C Tcl and the frozen P22-before VM
under C.UTF-8. Both entry paths replace a different unit on Tcl 8.4–8.6.
The baseline agrees with C Tcl on 9.0/9.1. The fixture checks UTF-8 hex
and length for results, covers a supplementary replacement into an
ASCII subject, and includes deletion, empty input, reversed bounds, and
an ASCII control. The reversed-bound row uses length because the unchanged
value's pre-existing legacy encoding behavior is outside replacement.

The candidate resolves bounds through the existing index owner, keeps
the compiled literal settlement, and routes the generic and bytecode
splices through tcl-cmd-core. The ASCII path avoids both unit vectors.
Non-ASCII replacements follow TclText's release units so isolated
surrogates survive splicing. The subject unit vector is built once
where necessary. Opcode paths keep whole-value and no-op identities.
The generic Tcl 9 pure-bytearray result representation is a separate
pre-existing representation gap, not covered by this candidate.

Formatting, diff checks, and combined-patch reverse-apply checks passed.
No Cargo command ran. The candidate and its runtime/WASM coverage remain
unverified.
