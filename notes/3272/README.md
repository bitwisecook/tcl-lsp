# #3272 with #3381 and #3341, paused 2026-12-24T10:18Z

Branch `claude/2.2.8-01-3272` at `3927a0bb8`, built on #3419's `a377c93fd`. No PR yet; `pr72.md` is the draft body
(its head, "Lost optimisations" and "Fix" text predate the last commit: `upvar 0 a($i) m` is a barrier again).

- On `944722072`: `rust-check` passes; suites pass except `an_operand_that_is_nan_keeps_its_error` (wrong
  expectation on 8.4, chunk 04); replays none worse. `prep-pr` never finished (disk full, then stopped).
- On `3927a0bb8`: the five program sets on 8.6 none worse, corpus as before, 14 of 14 tests of
  `computed_names_cli_opt`, the second reviewer's 8,725 programs none worse. Full gates not run.

`programs.tar.xz` holds `p` (1,575), `p2` (984), `p3` (144), `p4` (44), `p5` (540). `k.sh` builds and runs them,
`f72.sh` runs every gate. `review1` and `review2` are the independent reviewers' scripts;
`review2/programs.jsonl.xz` holds the programs of the second.

Of those 8,725, 66 are wrong on `3927a0bb8` (`review2/still_wrong_sorted.txt`), all of them on `rust` or v2.2.7 too:
42 #3346, 13 #3447, 4 read their own source file (no defect), 3 #3370, 2 #3347, 1 #3343, 1 new (#3472).
#3370 also fails in a procedure, when its body is not indented: `packed_sets_3370.py`.

Found by the reviews and in v2.2.7 too: #3436, #3437, #3446, #3447. `s4.tcl` is #3343. A callee that runs
`try … on error $v` or `catch {foreach $v …}` with `v` = `::n` (`r1.tcl`, `r2.tcl`) was reported wrong; both are right
on `rust` `b1337f041` and wrong only in v2.2.7, so nothing is filed.
