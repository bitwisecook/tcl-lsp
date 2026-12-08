# #2247 closure (2026-12-08)

PR #2790 merged by merge commit 3aa8dda2d after all 32 applicable CI checks passed (17 skipped) and the Codex
exact-head review of 9e8c3c789 completed with no findings or review threads.

    git merge-base --is-ancestor 9e8c3c789 origin/rust      # true; origin/rust = 3aa8dda2d
    gh api repos/bitwisecook/tcl-lsp/issues/2247            # closed, state_reason completed, labels bug,compiler

Fresh binaries built from merged rust 3aa8dda2d (tcl_probe.py --require-fresh, mtime 20:18:03Z):

- diag.txt (`--dialect tcl8.6 --show-suppressed --oracle`): original-direct draws only W143 at 2:1 (1-based);
  proc-direct draws W143 at 3:5 and the unused control W211 at 6:9; ensemble controls draw only the control
  W211. No W211 on `d`. Oracle: tclsh8.6 runs all four.
- lsp.txt (settled publishDiagnostics): the same rows at 0-based 1:0, 2:4 and 5:8.
- definition.txt: `$alpha` in the `::tcl::dict::with` body resolves to the dictionary word (1 location).
- rewrite-merged.txt: 27 scripts x pinned Tcl 8.4.20/8.5.19/8.6.18/9.0.5/9.1.0, original vs `tcl opt`: 135
  comparisons, 1 mismatch, also present in base (rmw-01 under 8.4: no `dict`, error-trace line moves).
