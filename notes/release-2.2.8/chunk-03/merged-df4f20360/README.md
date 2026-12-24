# PR #3428 on `rust` `df4f203608`

Eight issues closed: #3240, #3256, #3273, #3328, #3370, #3386, #3447 and #3472. #3403 stays open: its second form, `puts [array set k {a 1}]`, needs #3271 (PR #3419). On a trial merge of `df4f203608` with #3419's `56cb0bd3e1`, both of its programs are right.

Clean `ci` build with Rust 1.101.0. `replay.py` compares each program with its `tcl opt` output on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The sets that are not here are in `notes/chunk03-stop-20261224/programs` on the branch of that name, and `3476` is in `../merged-113a5c631/issue-3476`.

`issue-*`: 137 of 150 the same. The rest are 10 of #3403 (`b.tcl`) and 3 of #3447 on Tcl 8.4 to 8.6, which have no `array for`: the error is the same and its line number differs. `issue-3256/a.tcl` is also right (10 of 10) with `--disable O100,O102`. `tcl diag --dialect tcl8.6` gives nothing on `issue-3472`.

| Set | Same |
| --- | ---: |
| 3403 | 50/50 |
| 3472 | 60/60 |
| 3447 | 77/80 |
| 3476 | 50/50 |
| x | 710/710 |
| w1 | 10/10 |
| j | 70/70 |
| v | 60/60 |
| z | 250/250 |
| z4 | 50/50 |
| ms | 20/20 |
| n85 | 600/600 |
| both | 1630/1630 |
| q | 390/390 |
| qe | 170/170 |
| qo | 180/180 |
| qb | 220/220 |
| h | 270/270 |
| k | 600/600 |
| l | 410/410 |
