# #2415 — group 7 replay on current rust (2026-12-08)

Baseline `pair.py --tcl bin/tcl-ci-base-2262 *.tcl` (origin/rust 79857da25, baseline-79857da2.txt):
exact, no-else, in-proc, two-calls and twice differ on all five releases (e.g. exact: original `yes 2`,
rewrite `no 1`). catch-header (`if {[catch {bump n} msg]}`) differs on 8.5–9.1 (original `err foo`, rewrite
`foo`; 8.4 agrees) — the protected-body gap C51. Controls agree: elseif, ctl-while, ctl-peek, ctl-output-only.
