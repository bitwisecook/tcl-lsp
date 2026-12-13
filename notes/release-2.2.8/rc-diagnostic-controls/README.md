# Diagnostic controls for the 2.2.8 RC recheck

The [Tcl runtime results](reference-runtime.json) cover 19 programs on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. They include the reporter scripts for #2501, #2502, #2503 and #2505, the single-line #2505 example and the [#2576 follow-ups](../../2576/group6/README.md). These are reference runs in preparation for the RC build.

- The [#2499 read control](2499-dynamic-read-runtime.tcl) prints `2` on every release. The [write control](2499-dynamic-write.tcl) retains a dynamic variable name for W212.
- The [#2501 control](2501-missing.tcl) and [#2502 control](2502-missing.tcl) raise missing-variable errors on all five releases. The exact #2502 script uses `dict` and `lmap`, so the complete program runs on Tcl 8.6 and later.
- The [#2503 control](2503-nested-expression.tcl) leaves an ordinary nested expression for W114. The [#2505 control](2505-interpolated.tcl) reads an unset variable before `uplevel`. Both reported list forms print `hello`.
- The #2576 `a3` fixture prints `some text` and then raises a missing-variable error on all five releases. C10 tracks the missing W210 for that read.

The #2242 dry run used the reporter's reduced pack with and without a command `hover {}` block. On every Tcl profile, settled LSP preserved E002 at 2:0 and provided subcommand hover. The command tooltip is empty with the untouched pack. Adding the block displays the authored summary. The same pack's CLI checks retained E002 at 3:1 in the exact file, preserved the 9.0 directive case and left the sufficient-arity case clear. Repeat those probes on the RC build.

The fresh #2911 worktree build passed 85 diagnostic comparisons and ten pack hover checks. Run the pack CLI cases from the fixture project directory so the CLI loads its project-local pack. [Dry-run diagnostic positions](diagnostic-dry-run.tsv)
