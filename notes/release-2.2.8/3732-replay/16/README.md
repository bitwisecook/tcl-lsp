# Replay of chunk 16's issues of #3732 on merged `rust` a059a8b845

30 December 2026. Release builds of `tclvm` and the standalone runtime's `run_script` from eee624fa66, made from an empty target directory. a059a8b845 has the same code: `git diff eee624fa66 a059a8b845` names only the test data `process_names.tcl` and `.expect`.

`run.py TCLVM RUN_SCRIPT` runs each program in `programs/` in tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 (#3664 from 8.5, which has `dict`) and compares standard output, the first line of the error and whether a signal ended the program. `output.txt`: no differences. The timings (`time-*.tcl`, `timings.txt`) use one CPU and the Tcl 9.0 profile.

| Issue | Result | What is left |
|---|---|---|
| #3640 | Repaired. One `lappend` in `tclvm` takes 3.4 µs at 2,000 elements and 4.4 µs at 80,000 (was 6.1 and 358). The same for an array element. | tclsh takes 0.06 µs: general speed of interpretation, not this issue. |
| #3641 | Repaired. At 200, 2,000 and 20,000 keys `dict get` takes 16, 16 and 25 µs in `tclvm`, 15, 24 and 21 µs in the standalone runtime (at 20,000 keys it was 515 and 350). `dict set` takes 12, 10 and 15 µs in `tclvm` (was 9,020 at 20,000), 20, 22 and 23 µs in the standalone runtime. Building 20,000 keys takes 0.11 s in `tclvm` (was about 50 s) and 0.29 s in the standalone runtime (was 0.2 s). | General speed, as above. These times include the loop and `expr`. |
| #3664 | Repaired. The issue's program, and `dict for`, `map`, `filter`, `with`, `update`, `foreach` and `lmap` with five changes to the walked variable, print what tclsh prints in both runtimes. No crash. | The address sanitizer was not run again on this build. |
| #3665 | Repaired. `{foo$a}`, `{a[b}` and `{a\b}` as commands, alone and inside `[...]`, match in both runtimes. | Nothing. |
| #3694 | Repaired. All programs of the issue match in both runtimes. In Tcl 9.0.5's `namespace.test` 315 of 319 pass, 3 are skipped as in tclsh, and namespace-55.2 fails in both. | 55.2 needs `::tcl::unsupported::getbytecode`. Two rare differences in `tclvm`, named in the issue's comment: a namespace that a delete trace creates again under the deleted name is lost, and `namespace current` through an alias from a child interpreter answers `::`. |
| #2978 | Not repaired, stays open. In `tclvm` 40,000 `set` commands take 19 s and 20,000 procedures 26 s (4,000: 1.8 s). | A patch for pull request 10 brings the 40,000 commands to about 4 s. The 20,000 procedures (binding analysis) stay. |
