# #3425, #3439, #3446, #3451 and #3505 on merged `693f14fdf`

[PR #3522](https://github.com/bitwisecook/tcl-lsp/pull/3522), head `bb7a53291e`, merged as `693f14fdf`. CI passed on the head, and its review has no finding.

A build of the merge in an empty target directory: `cargo build -p tcl-cli -p tcl-vm-cli` with `opt-level=1` and Rust 1.101.0. Hashes are in [binary-sha256.txt](binary-sha256.txt).

`replay.py TCL TCLVM OUT` writes the programs of the issues and their table rows, and runs each under tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 (`try` and `lmap` from 8.6), after `tcl opt --profile full`, and in `tclvm`. Stdout and exit status must equal tclsh's on the original.

| Issue | `tcl opt` runs | wrong | `tclvm` runs | wrong | wrong before (`226836875`) |
|---|---|---|---|---|---|
| #3425 | 20 | 0 | 20 | 0 | 0; #3410 had fixed it, #3522 adds the test |
| #3439 | 45 | 0 | 45 | 0 | 29 `opt` |
| #3446 | 45 | 0 | 45 | 0 | 25 `opt` |
| #3451 | 33 | 3 | 33 | 0 | 17 `opt` |
| #3505 | 130 | 0 | 130 | 0 | 4 `opt`, 70 `tclvm` |

The three wrong runs of #3451 are `set z [lmap a($i) {1 2} {set i}]` on 8.6, 9.0 and 9.1 (`3451-7.tcl`). That form is [#3343](https://github.com/bitwisecook/tcl-lsp/issues/3343), fixed on `claude/2.2.8-13-3343`, not merged yet.

Generated programs, original against `tcl opt --profile full` ([generators](../stopped-2026-12-24)):

| Set | Releases | Runs | Wrong |
|---|---|---|---|
| `t3439`, `STEP=9` | 8.6, 9.0 | 928 | 0 |
| `t3446`, `STEP=20` | 8.6 | 387 | 0 |
| `t3425` | 8.6 | 2,156 | 0 |

Results: [results.txt](results.txt), and [the same on `226836875`](results-before-226836875.txt).
