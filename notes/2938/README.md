# #2938 parse-fault frame endpoints

A standalone TclVM runner linked against the current #2941 build reproduced the first-command `uplevel` and `eval` frame gap in the [C164 control](../2172/group11/vm-empty-prefix.tcl). The runner selects the release profile, injects `BytecodeCompileService::for_profile` and evaluates each archived script. The #2941 patch works on array names and uses the existing parser and frame code.

The [parse-error matrix](../2172/group11/parse_error_frames.tcl) and [nested frame controls](../2172/group11/frames.tcl) matched Tcl 8.4–9.1. In the [endpoint matrix](../2172/group11/endpoints2.tcl), the 28 rows on each release agree after removing the omitted `uplevel` body frame from the comparison. The error message and quoted command text agree byte for byte. Recheck the endpoint controls on a fresh build of the issue's own worktree before updating C27.

For [C163](../2160/group12/einfo4.tcl), running the archived procedure inside a top-level `catch` gives `(procedure "t4" line 5)` in Tcl 8.4.20 and 8.5.19 and line 2 in the VM runner. The [single-loop control](../2160/group12/einfo5.tcl) reports line 3 in both. Recheck the exact file-run frames with `tclvm` and the standalone runtime before changing the procedure-line owner.

The new VM CLI test `a_body_that_fails_to_parse_keeps_its_eval_or_uplevel_frame` ran against the baseline harness and exited 101 at the missing Tcl 8.4 `uplevel` frame. The archived control also covers `eval`, a malformed command after a complete command and a procedure body. Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 each return the expected frame suffixes.

The new lexer regression `a_nested_fault_ends_the_frame_at_the_release_selected_byte` failed to compile against the baseline with E0599. The candidate exposes the fault through `ParseCut::fault`, applies the release's endpoint through `ParseFault::frame_end` and carries the fault into compiler and standalone-runtime error frames. The VM candidate also uses the existing body-frame formatter when `eval` or `uplevel` fails before starting a body activation. Product verification and gates are pending.

The candidate lexer module passed all eleven parse-cut tests in a standalone Rust test binary. The 8.4 procedure control expects `(compiling body of proc "p", line 1)`, while 8.5–9.1 expect `(procedure "p" line 1)`, as recorded from the pinned interpreters.

## C163 reduction

In the [nested-loop control](repros/c163-nested-loop.tcl), `error example` precedes an empty inner `foreach` in the outer body. Native Tcl reports procedure line 3 on all five releases. The exploratory TclVM runner reports line 2 with the same message and command text. The [single-loop control](repros/c163-single-loop.tcl) reports line 3 in both. A procedure bytecode dump shows the single loop emitted inline and the nested example emitted as a runtime invocation marked `ReleaseCompiled`. That invocation runs the body as a separate script. Its body-relative line must be translated to the procedure's line before the procedure frame is logged. The original `einfo4.tcl` and `einfo5.tcl` remain the exact reports for product rechecks.

The VM runner using the file-entry path also matched the failure reported for einfo4.tcl. Tcl 8.4.20 and 8.5.19 report line 5 and the VM reports line 3. The same comparison was byte-identical for the einfo5.tcl control and for the later releases. The [new VM CLI regression](repros/c163-procedure-lines.tcl) adds a compiled caller with simple, nested, and continue-then-error loops. The five references agree on procedure lines 3, 3 and 5. The baseline regression exited 101 with VM lines 3, 1 and 1. The candidate carries the body's existing word line through the VM's nested-script line metadata. The fresh product replay is pending.
