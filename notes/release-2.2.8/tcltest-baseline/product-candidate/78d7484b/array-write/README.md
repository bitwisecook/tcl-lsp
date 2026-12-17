Both local gates passed on `78d7484bd95af65510ebddd2b134fc0c20f219d5` on `rust` `c3039519`. All 21 focused compiler checks and all 30 smoke tests passed. Fresh products used the gated isolated worktree; the binary hashes and exact raw positions are retained with the logs.

The three array controls match all 15 pinned Tcl and fresh CLI runs and three settled LSP comparisons. The restored element stays clear, the before-write read warns at 5:10 and the different-array read warns at 6:10 (one-based). Four pinned and four fresh CLI dictionary comparisons and one settled LSP comparison retain the named input at 9:17. No focused CLI result contains suppressed W210.

The additional same-array different-key control confirms the known conservative limit. Tcl fails at the absent element. Fresh CLI and settled LSP leave it unclassified after whole-array invalidation. See the pinned native results under `control-review/array-write/same-base-other-key`.
