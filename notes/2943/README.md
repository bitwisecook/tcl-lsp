# #2943 load-time call order

`rust` already carries `ca43e8791`, which moved `interp` existence checks to `interprocedural::eager::EagerInvocations`. The executable compiler and server sources have no remaining references to the earlier `CallGraph`. The existing [#2289 regressions](../2289/group12/README.md) cover the uncalled creator and a creator called before the read.

The [original witness set](../2289/group12/witness) includes direct and transitive calls, calls after the interpreter read, caught misses, and `interp create` inside a command substitution. All 72 reference runs of these nine cases agree on Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. A clean build from the dedicated worktree at `fb95256f8` verified the fix.

Build `tcl-cli`, `tcl-lsp-server` and `tcl-vm-cli` from that checkout. Replay the nine cases with `tcl_probe.py diag --require-fresh --show-suppressed`, settled LSP diagnostics, the eight pinned Tcl builds and `tclvm --tcl-version`. All 72 CLI and settled LSP pairs agree. All 72 TclVM transcripts match the reference stdout, stderr and exit status byte for byte. The exact uncalled creator points at CLI 5:13 and LSP 4:12. The caught pre-creation read points at CLI 4:20 and LSP 3:19.

`cargo test --locked -p tcl-compiler --lib 2289` passed all five regressions on the same checkout. `git merge-base --is-ancestor ca43e8791 origin/rust` succeeds, and `git grep -w CallGraph -- rust/tcl-compiler/src rust/tcl-lsp-server/src` finds no remaining consumers. GitHub is closed as completed. [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2943#issuecomment-7718083378)
