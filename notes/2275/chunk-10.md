# Child alias operations

The reported child creation, listing and invocation now use the same registration owner as [#2269](../2269/README.md). The shared fixture also covers description, prefix arguments, deletion using the original token after rename, missing-token and missing-interpreter errors, and the 8.4/8.5 child alias usage spelling.

The complete shell-parity suites of both runtimes passed on `a60508672` with file and stdin entries built from Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. All four archived TclVM cross-interpreter alias tests passed. The child fixture and expectations are `rust/tcl-vm/tests/data/tclsh_parity/child_alias_tokens.{tcl,expect}` on the shared `codex/2.2.8-10-2269` work branch.
