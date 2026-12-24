# Replay of PR #3440 after its merge

`rust` `1fc9525817a6ed6ae83890c1637cf32bd6b0f3f8`, built from a clean checkout.

- `diff.py -b BIN -r RELEASES -m opt,agg,minagg FILE` runs each program before and after `tcl opt` (default and `aggressive`) and `tcl minify --aggressive`, against the pinned tclsh in `$TCL_TREES`.
- `programs/issues*.tcl`, `i3488.tcl`, `g3356.tcl` and `g3497.irul` hold the programs of the issues. `g2990.tcl`, `g3003*.tcl` and `c208.tcl` hold those of the audit findings.
- `replay.txt` is the output. With `tcl opt` every program agrees. With `minify --aggressive` ten differ, none through a fold:
  - `c114` is #3494 (a backslash at the end of the file).
  - `n7`, `n7c`, `lassign`, `nested`, `dictmap`, `strcat` and `infoargs` raise the same error before and after; its text holds the shortened subcommand or option.
  - `split-empty` and `split-empty-6` have an unbalanced brace in the program itself, and minifying drops the unfinished command.
  - `f3356` prints its own source file, which minifying changes.
- The iRule result is what BIG-IP 21.1.0.4 gives (`bigip-21-question-answers`).

A wider set of 3,000 runs on 8.4 to 9.1 has 40 wrong ones, in six programs, all #3386 (chunk 03).
