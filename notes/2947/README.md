# #2947 body labels and execution namespaces

The [collision control](repros/body-label-collision.tcl) defines a procedure named `::apply#0` and also includes a global lambda with the same synthetic label. The [renamed control](repros/body-label-control.tcl) changes only the procedure's name and call. An explicit lambda namespace switches `q` to the worker command on releases with `apply`. Tcl 8.4 runs that branch through `namespace eval`.

Run `tclsh8.6 repros/body-label-collision.tcl` from this directory and repeat for the renamed control. On Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0, both scripts print `global` then `worker`, exit 0 and have empty stderr. The 16 native results establish the controls. An exploratory `fb95256f8` build from the #2943 worktree preserved both scripts in all 96 generic and release-specific rewrite comparisons, including stdout, stderr, Tcl result and exit status. Fresh issue-worktree verification and a regression that checks the unit identity are pending.

Current `rust` stores an execution namespace on the IR procedure used for a synthetic body. Its registration still derives that namespace from the synthetic key. The eager invocation walk uses `::top` for top-level and method calls and passes synthetic keys as callers. `Defined::of` can still look up a procedure's name in the synthetic body map. C119 covers that identity overlap. C120 covers the execution namespace and still needs a product witness for a non-global top-level build.

The [dynamic namespace control](repros/namespaced-script-target.tcl) runs the same source as a script in `::worker` and then in `::`. The fresh `d74864b26` products agree with all eight Tcl interpreters and produce no CLI or settled LSP diagnostics. The first execution prints `{worker 7} {global 11}` and the second prints `{worker 7} {worker 11}`. Both exit 0 with empty stderr. This exercises the non-global script compilation entry point. A failing consumer verdict is still needed for C120.

The [definition-reach repro](repros/definition-reach-collision.tcl) and [renamed control](repros/definition-reach-control.tcl) expose a C119 optimisation difference. Run `tcl opt --profile full --dialect tcl9.0` on each file. Fresh `3fcb00263` products retain `set unused [::consumer $x]` in `::apply#0` and eliminate it with O126 in `::wrapper`. The generic profile and Tcl 8.5–9.1 show the same difference. Tcl 8.4 eliminates the assignment in both files. CLI and settled LSP diagnostics agree in all 16 rows, and the TclVM transcripts match the Tcl references. The 96 original and rewritten comparisons across six profiles and eight Tcl references match stdout, stderr, Tcl result and exit status. The dedicated issue worktree still needs to reproduce the distinction.

The dedicated `codex/audit-2947-body-identity` worktree starts at `rust` `91bc60a18`. The CLI regression checks that the body label leaves the same O126 decision as the renamed control. The compiler regression checks the two call positions in a script lowered in `::worker`, one for a local head and one for an explicitly global head. Both are staged for the fresh baseline and fail-first runs.

The worktree advanced to `rust` `599108928` after #2945 merged. The regression diff is byte-for-byte unchanged. The dedicated fresh replay and fail-first tests are queued behind #2946.

The [method namespace control](repros/method-namespace.tcl) gives a TclOO receiver its own `run`, leaves an explicitly global `::run` in the method, and runs a nested script in `::worker`. Run `tclsh8.6 repros/method-namespace.tcl` from this directory. The pinned Tcl 8.4–9.1 interpreters print `receiver global worker` and exit 0, with the 8.4 and 8.5 branch exercising the explicit script and global heads without TclOO. A separate eager-invocation regression checks that an unknown receiver namespace leaves the relative method call unnamed, while the qualified head and nested script resolve at their own source positions.

The call-site scan also gets a separate non-global regression. The top-level script is lowered in `::worker`, then the call-site scan must attribute `run worker` to `::worker::run` and `::run global` to `::run`. This checks parameter evidence independently of the eager invocation position test.

The [method label control](repros/method-label-collision.tcl) makes the method and lambda both appear as `::oo::apply#0` in the compiler's body maps. Their locals and executable bodies are distinct. All eight pinned Tcl builds print `method` followed by `lambda` with empty stderr and status 0. The compiler regression checks that the method has its own `methodLocal` and the lambda keeps `lambdaLocal`. It is queued with the dedicated product baseline.

The dedicated fresh baseline at `599108928` started after the two local gates passed for #2946. It rebuilds the CLI, LSP server and TclVM first, then replays five fixtures across eight interpreters, two method controls across the same matrix, and 192 original-versus-rewritten executions before the fail-first tests.

Fresh `599108928` products passed 56 CLI and settled LSP comparisons with matching TclVM transcripts across all eight pins. They also passed all 192 original-versus-rewritten comparisons of stdout, stderr, Tcl result and exit status. The collision still keeps `set unused [::consumer $x]` where the renamed procedure removes it on the generic and Tcl 8.5–9.1 profiles. Tcl 8.4 removes it in both. The regressions are running on the same tree.

The fail-first commit `4710f5c76` records five expected failures. O126 retains the assignment in `::apply#0`. The script's eager graph has no edge to `::worker::run` at offset 58, and literal call-site evidence for its `worker` argument is missing. The relative and qualified method heads both enter the global procedure at offsets 153 and 165, where only the qualified head has a proven global target. The lambda with the method's label loses its `lambdaLocal`. The compiler candidate is running. [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/2947#issuecomment-7733020921)

At `2a4306281`, `cargo test --locked -p tcl-compiler --lib` passed 7,166 tests with zero failures and two existing ignored tests. This includes both eager namespace cases, the non-global call-site evidence and the method/lambda CFG case. The candidate uses explicit execution namespaces for command lookup and typed body identities for variable facts, CFG reuse and definition reach. Fresh CLI, settled LSP and TclVM comparisons and the focused O126 regression are running next.

Fresh `2a4306281` CLI, LSP server and TclVM products passed the same 56 diagnostic and execution comparisons and all 192 rewrites. The candidate removes the dead assignment in both procedure-label variants on every profile. All original and rewritten Tcl runs agree on stdout, stderr, the result and exit status. The focused CLI test passed. The complete `tcl-compiler` and `tcl-cli` suites are running.

The complete `cargo test --locked -p tcl-compiler -p tcl-cli` run passed 11,184 tests and doctests on `2a4306281`, including all five regressions, with zero failures and six existing ignored tests. The branch merged current `rust` `7a085a92c` into `1b58da135`. Its fresh replay and repeated suites are queued behind the #2946 merged replay.

Fresh integrated `1b58da135` products repeated all 56 CLI, settled LSP and TclVM comparisons and 192 exact Tcl rewrites against the eight pinned releases. The collision and renamed control both lose the same dead assignment. The touched-crate suites are running again on this head.

The integrated `1b58da135` head passed the complete `tcl-compiler` and `tcl-cli` suites again with 11,184 passes, zero failures and six existing ignored tests and doctests. The command-role ledger refresh and value-transfer drift check run before the two required local gates.

The generated registry ledger and value-transfer checks passed on the integrated tree. Clippy requested simpler raw-string delimiters in the CLI regression. Commit `aaf0415d0` preserves the exact Tcl fixture bytes and assertions, and the focused CLI regression passes on that head. `make rust-check` passed, and `make prep-pr` is running.

Both local gates and all 30 smoke tests passed on `aaf0415d04ef37d328b10a5abb492926d9272a9e`. [PR #3036](https://github.com/bitwisecook/tcl-lsp/pull/3036) is open against `rust` `7a085a92c`.

The exact `aaf0415d04ef37d328b10a5abb492926d9272a9e` review completed with no findings or unresolved items. CI is running. [Review receipt](https://github.com/bitwisecook/tcl-lsp/pull/3036#issuecomment-7735615435)

[PR #3036](https://github.com/bitwisecook/tcl-lsp/pull/3036) merged at `rust` `4aea90ba684e386d773c9bd4430641fef8f75388` after 32 passing CI checks, 16 expected skips and a clean review. The fresh merged verification is queued behind the active #2933 tests.

[PR #3036](https://github.com/bitwisecook/tcl-lsp/pull/3036) merged at `rust` `4aea90ba684e386d773c9bd4430641fef8f75388` after 32 passing CI checks and a clean review. The fresh merged build passed all 56 CLI, settled LSP and TclVM comparisons, all 192 exact Tcl rewrites and all five focused regressions. GitHub is closed as completed. [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2947#issuecomment-7736574813)

The merged binaries were built from a clean shared target. CLI and settled LSP diagnostics and the TclVM results are identical to the baseline in each of the 56 rows. The 192 rewrites all preserve stdout, stderr, Tcl result and exit status. O126 removes the dead assignment for both labels. The two eager tests, call-site namespace test, shared-label method/lambda CFG test and CLI O126 test all pass on the merged tree.
