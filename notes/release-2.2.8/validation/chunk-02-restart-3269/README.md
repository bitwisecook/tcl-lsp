# PR 3269 merged replay (#3084)

Merge `20ba2fb838`, clean `ci`-profile build in its own worktree and target directory, probed with `tcl_probe.py --require-fresh`.

- `replay.py` runs each file in `fixtures/` under pinned tclsh 8.4 to 9.1, the fresh CLI and the settled LSP. Positions are 1-based. Files named `-try` start at 8.6, where `try` exists.
- `merged-20ba2fb838.json` and `.txt`: 147 rows, none bad, CLI equal to LSP in all of them. The #3084 repro and its nested, loop and `try` forms are silent. Every `control` file reports W210 at the read Tcl rejects.
- The fixtures of PR 3242 (#3144, #3145, #3153, #3154) are included and still pass.
- tcllib 2.0 and `samples/`, on the identical tree `21d8e04adf`: 595 W210 before and after, none new or lost.

Not covered: #3228, #3270, #3275, #3279 and #3280.
