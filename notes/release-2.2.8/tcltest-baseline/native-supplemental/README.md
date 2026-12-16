# Native replay of the supplemental #2959 LSP fixture

All five pinned shells produced the same results. The 567-byte fixture is the unmodified raw Tcl string in `tcltest_w210_distinguishes_eager_words_and_selected_scripts_2959` at candidate `e5052430cc0d03d9d6336f33ab646d3fbd2227f8`. Its SHA-256 is `0972d5aaabed216e833f79f99a3c82a08131224187cdc8e9d3b651a7d05c8c76`. [Extracted fixture](selected-scripts.tcl) · [Per-release results](results.tsv)

| Case | Outcome on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 |
| --- | --- |
| `setup-1` | Passes with `{1 1 0}`. The body sees the caller's `caller` and setup's `prepared`, and `info exists notSet` returns zero. |
| `duplicate-1` | Passes with `{0 {$data}}`. The final `-body` is selected, the inactive expression operand is skipped, and the braced data is literal. |
| `missing-1` | tcltest reports an absent read of `missing`. |
| `quoted-1` | tcltest reports an absent read of `quotedOperand`. |
| `array-1` | tcltest reports an absent read of `arrayKey`. |
| `eager-1` | Tcl reads the unset `target` while constructing the `-result` argument, before the test invocation. The script ends at line 12 with `can't read "target": no such variable` in stderr and exit 1. |

Every release ran the fixture directly with default verbosity and then ran the same bytes with tcltest arguments `-verbose 'pass error'` to print the two passing cases. Both invocations produced the same three tcltest errors and final eager error. The [transcripts](transcripts.json) include the `raw`, `verbose` and `version` commands, stdout, stderr and exit statuses for each pinned release.

```bash
TCL_LSP_TCL_BIN_DIR=/path/to/pinned/tclsh-directory python3 replay.py
```
