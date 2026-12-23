# PR 3286 merged replay (#3249)

Merge `852ad9b10a`, clean `ci`-profile build in its own worktree and target directory, probed with `tcl_probe.py --require-fresh`.

- `replay.py` runs each file in `fixtures/` under pinned tclsh 8.4 to 9.1, the fresh CLI and the settled LSP. Positions are 1-based. Files named `-try` start at 8.6, where `try` exists, and `-85` at 8.5.
- `merged-852ad9b10a.json` and `.txt`: 246 rows, none bad, CLI equal to LSP in all of them. Setting `::x` and reading `x` in a test body, or the reverse, is silent. Every `control` file reports W210 at the read Tcl rejects.
- The run had one more row, `3249-incr-qualified` on Tcl 8.4, removed afterwards as a fixture error: before 8.5, `incr ::x` on an unset variable is itself the error, so the script stops there and never reads `x`. The product was silent.
- The fixtures of PR 3242 and PR 3269 are included and still pass.
- tcllib 2.0 and `samples/`, on the PR head `472018fabc`: 595 W210 before and after, none new or lost.

Not covered: #3288 and #3291.
