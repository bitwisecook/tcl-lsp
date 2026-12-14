# #2938 parse-fault frame endpoints

A standalone TclVM runner linked against the current #2941 build reproduced the first-command `uplevel` and `eval` frame gap in the [C164 control](../2172/group11/vm-empty-prefix.tcl). The runner selects the release profile, injects `BytecodeCompileService::for_profile` and evaluates each archived script. The #2941 patch works on array names and uses the existing parser and frame code.

The [parse-error matrix](../2172/group11/parse_error_frames.tcl) and [nested frame controls](../2172/group11/frames.tcl) matched Tcl 8.4–9.1. In the [endpoint matrix](../2172/group11/endpoints2.tcl), the 28 rows on each release agree after removing the omitted `uplevel` body frame from the comparison. The error message and quoted command text agree byte for byte. Recheck the endpoint controls on a fresh build of the issue's own worktree before updating C27.

For [C163](../2160/group12/einfo4.tcl), running the archived procedure inside a top-level `catch` gives `(procedure "t4" line 5)` in Tcl 8.4.20 and 8.5.19 and line 2 in the VM runner. The [single-loop control](../2160/group12/einfo5.tcl) reports line 3 in both. Recheck the exact file-run frames with `tclvm` and the standalone runtime before changing the procedure-line owner.
