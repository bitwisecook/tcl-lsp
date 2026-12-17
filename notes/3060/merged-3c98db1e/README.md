# #3060 C249: merged replay on `rust` `3c98db1e`

Chunk 14, 2026-12-17. PR #3127 (`claude/2.2.8-14-3060`, head `4efca714`) merged at `3c98db1e3a1534c32a2eba5ff032552c5603d5d0`. This replay used a clean build of the merge: `cargo clean`, then debug `tcl` and `tcl-lsp-server`, with `tcl_probe.py --require-fresh` reporting fresh. Tcllib 2.0 modules on `TCLLIBPATH` for the tclsh oracle. The raw output is in [replay.txt](replay.txt).

- The reporter's three `create` calls ([repro](cases/repro.tcl)) give 0 diagnostics on tcl8.6, tcl9.0 and tcl9.1, AGREE_CLEAN with tclsh 8.6.18, 9.0.5 and 9.1.0, and 0 diagnostics in settled LSP on 8.6 and 9.0. Before the fix they drew E003 at 5:36, 6:40 and 7:46.
- `new` on all three classes and a user subclass of `tcl::chan::events` ([forms2](cases/forms2.tcl)) are clear in the same cells.
- Controls: without `package require` ([c-norequire](cases/c-norequire.tcl)) W120 still fires at 1:8, the #3039 control; `create` with no name ([c-noname](cases/c-noname.tcl)) gives E002 at 2:1. Both agree with tclsh.

Fix: `rust/tcl-registry/src/commands/tcllib/misc_ext.rs` models the three `virtchannel_core` commands as TclOO class factories (`create`, `new`, `destroy`, manufacturers and object-class methods). The regression is `diag_accepts_tcllib_virtchannel_class_constructors` in `rust/tcl-cli/tests/cli.rs`. Gates: `make rust-check` and `make prep-pr` passed on `40771cf2`. On the merge, `cargo test -p tcl-registry` gave 1491 passed and the `tcllib` CLI tests 3 passed. The exact-head Codex review was clean.

Issue verification: https://github.com/bitwisecook/tcl-lsp/issues/3060#issuecomment-7822806164
