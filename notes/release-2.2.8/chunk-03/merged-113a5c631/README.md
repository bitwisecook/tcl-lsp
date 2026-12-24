# PR #3417 on `rust` `113a5c631f` (#3289, #3476)

Clean `ci` build with Rust 1.101.0. `replay.py` compares each program with its `tcl opt` output on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The sets other than `3476` are in `notes/chunk03-stop-20261224/programs` on the branch of that name.

| Set | Same |
| --- | ---: |
| 3476 | 50/50 |
| z | 250/250 |
| z4 | 50/50 |
| ms | 20/20 |
| q | 390/390 |
| qe | 170/170 |
| qo | 180/180 |
| qb | 220/220 |
| h | 270/270 |
| k | 600/600 |
| l | 410/410 |

W211 with `tcl diag --dialect tcl8.6` on `issue-3476`: `a.tcl` and `b.tcl` at 2:15 and 3:15. The programs in `issue-3289` print `3` before and after, also under `aggressive`.
