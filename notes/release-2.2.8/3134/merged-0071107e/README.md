# #3134 (C301): post-merge verification on `rust` 0071107e

The fix landed in two PRs, both merged under Q10.2:

- **#3197**, merged at c02f417f (head abf50fca). O126's scope guard and the manager's const-dead-store coupling exempted only rooted names (`::a::b`). They now also exempt relative qualified names (`a::b`, or `c::d` inside a namespace).
- **#3200**, merged at 0071107e (head 4cf3dff8). This is a fix-forward. The post-merge replay of c02f417f (`first-merge-c02f417f/`) was partial: under `aggressive`, propagation folded the read in `set a::b 3; set y $a::b; return $y`, and O108's ADCE fixpoint then deleted the store. O126, O108 and the manager now share one predicate, `elimination::names_namespace_variable`.

## Defect

`proc p {} {set a::b 3; return}` was rewritten to `proc p {} {; return}`, so a later `puts $a::b` failed. A relative qualified name names a namespace variable that outlives the procedure.

## Regression test

`opt_keeps_a_store_to_a_relatively_qualified_variable` covers 6 forms plus a `y(a::b)` local control, under `full` and `aggressive`, on tclsh 8.4–9.1. It was red first for each part: at 88c665e6, before the `manager.rs` change, and at 1a9f2cec.

## Post-merge replay

The replay ran from a clean release build of 0071107e. The script is `postmerge.sh`; its output is `postmerge.log`.

| Check | Result |
|---|---|
| `repros/`: 20 scripts × `full`/`aggressive` × 8.4–9.1 | 200/200 match tclsh (on c02f417f: 195/200, with `m1` wrong under `aggressive`) |
| Steward harness: all 1,135 fixtures, `full` on 8.4–9.1 | 5,670 MATCH, 5 MISMATCH |
| Steward harness: the 275 `agg` fixtures, `aggressive` on 8.6/9.1 | 548 MATCH, 2 MISMATCH |
| #3149 replay, 1,400 cells | identical after normalising line numbers and file names |
| C52 witness | folds in 20/25 cells |
| CLI tests for C301, C348, C345, C331 and C52 | 5/5 pass |

The only remaining mismatch is `h_qual_caller_write3` (E1, #3169), which was already there before this change.

A relative pair `set a::b 1; set a::b 2` now keeps both stores, as `::a::b` always did.
