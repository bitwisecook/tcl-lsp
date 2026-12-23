# PR 3242 merged replay (#3144, #3145, #3153, #3154)

Merge `1366858ed3`, clean `ci`-profile build in its own worktree and target directory, probed with `tcl_probe.py --require-fresh`.

- `replay.py` runs each file in `fixtures/` under pinned tclsh 8.4 to 9.1, the fresh CLI and the settled LSP. Positions are 1-based.
- `merged-1366858ed3.json` and `.txt`: 90 rows, CLI equal to LSP in all of them. The 85 rows for these four issues match Tcl: the repros are silent and every `control` file reports W210 at the read Tcl rejects.
- The other five rows are `3084-issue.tcl`, which that merge does not fix. They pass once #3084 lands.
- `corpus-*` are `samples/tcl/09_long_code.tcl` and tcllib `textutil/split.tcl`: no W210 left.
- tcllib 2.0 and `samples/`, on the identical tree `304407112a`: 598 W210 before, 595 after. Gone: `09_long_code.tcl` 186:21, `split.tcl` 76:13 and 77:55, all false. None is new.

Cases left silent, as in v2.2.7: #3250 and #3251.
