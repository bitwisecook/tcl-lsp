# Chunk 08, PR #3438 on merged `rust` `bbe237a204`

Built from an empty target folder with Rust 1.101.0. SHA-256: `tcl` `9666e901…e261`, `tcl-lsp-server` `1ac18d0b…a69c`.

| Check | Result | Issues |
|---|---|---|
| `../../chunk-08-handoff/optimiser/batch.py`, Tcl 8.4 to 9.1 | 23,320 runs, 30 wrong: all are B10 and B12 of #3450, which stays open | #3262 #3282 #3293 #3294 #3340 #3385 #3441 #3456 #3495 #3496 #3508 |
| Completion cases (`../../chunk-08-handoff/editor`) | 98 of 98 right | #3019 #3278 #3458 |
| `edm.py SERVER` | 21 of 22 right; the wrong one is #3567 | #3170 #3227 #3248 #3263 #3264 #3459 #3511 |
| `ren.py SERVER 5` | 40 runs, the same answer each time | #3017 |
| `loops.py SERVER` | 20 programs, 2 wrong (`ns-eval`), as on `rust` before | names a loop makes |
| `collision.py SERVER` | a taken name is refused | review finding |
| `tcl diag --dialect tcl8.6 w3421.tcl` | no diagnostics; E002 and W001 before the merge | #3421 |
| `cargo test -p tcl-lsp-server --test e2e` | 1,979 pass, 0 fail | all editor issues |

Not replayed on the clean build: #3460. No input makes a diagnostics worker panic, so only its unit tests cover it. They passed on the same tree before the merge.

Notes for closing:

- #3441 is wider than its title: also a computed global written by a condition's procedure.
- #3262 also covers `interp create`, and user procedures as well as builtins.
- #3282 also covers a `proc` that replaces an alias.
- #3227: the spelling in the report was already right; `fwk::step` and `step` inside the namespace were not.
- #3450 is not fixed. Its cases are right with #3419 merged as well.

Follow-ups filed: #3566 (`upvar` through a helper's `uplevel` script or `apply`) and #3567 (Find References in a pack body right after opening).
