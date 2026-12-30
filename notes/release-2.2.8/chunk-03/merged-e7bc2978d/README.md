# PR #3693 on `rust` `e7bc2978d0`

A second replay beside the steward's, whose comments closed the issues. #2551 stays open.

Clean `ci` build of `e7bc2978d0`, Rust 1.101.0 (`tcl 2.2.7-2846+ge7bc2978`). `issues.py` takes every Tcl program from the text and comments of the issues and compares it with its `tcl opt --profile full` output on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. "Before" is `9587b250c2`.

| Issue | Same before | Same on the merge |
| --- | ---: | ---: |
| #3296 | 0/5 | 5/5 |
| #3338 | 5/15 | 15/15 |
| #3345 | 0/15 | 15/15 |
| #3570 | 5/10 | 10/10 |
| #3340 | 20/20 | 20/20 |
| #3297 | 6/10 | 10/10 |
| #3347 | 1/30 | 30/30 |
| #3406 | 5/10 | 10/10 |
| #3407 | 12/25 | 25/25 |
| #3436 | 0/15 | 15/15 |
| #3437 | 0/5 | 5/5 |
| #3507 | 0/5 | 5/5 |
| #3566 | 5/10 | 10/10 |
| #3085 | 25/25 | 25/25 |
| #3344 | 1/35 | 35/35 |
| #3089 | 5/20 | 20/20 |
| #3636 | 0/5 | 5/5 |
| #3637 | 0/10 | 10/10 |
| #3638 | 0/5 | 5/5 |
| #3667 | 7/30 | 30/30 |
| #3668 | 0/10 | 10/10 |
| #3670 | 1/5 | 5/5 |
| #3672 | 0/5 | 5/5 |
| #3686 | 0/5 | 5/5 |
| #3408 | 0/10 | 10/10 |
| #3654 | 1/5 | 5/5 |
| #3655 | 0/5 | 5/5 |
| #3666 | 1/5 | 5/5 |
| #3678 | 5/5 | 5/5 |
| #3605 | 27/30 | 30/30 |
| #3660 | 10/10 | 10/10 |
| Total | 142/400 | 400/400 |

- #3340 and #3085 were already right before; #3678's program gives the same text before too, and is only a control here.
- #3660: `3660.py` runs `tcl minify` with `--compact`, `--aggressive` and `--compact --isolated` on the program of the issue (Tcl 8.6.18, Tcllib 2.0). Before, all three fail; on the merge all three are right.
- #3567 is about the language server and has no program for `tcl opt`. Its test is `references_read_the_open_documents_under_packs_that_load_late_3567`, which I did not run again on the merge.
- Random programs (`wfold` and `whide`, Tcl 8.6, seed 881, 400 each): none is worse than before the merge, 23 are better. Two of `whide` stay wrong, as before: a store is lost in `set r [list [incr {*}{n 3}]]` and in `set r [coroutine co eval {set k $n}]`. The repair is planned for pull request 9.
