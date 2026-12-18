# #3184 (C345): post-merge verification on `rust` c994f2eb

PR #3193 merged at `rust` c994f2eb (head 057eddae) on 2026-12-18 under Q10.2.

## Defect

A callee that links a caller variable through a computed name (`set v n; upvar 1 $v x`) can read, write and unset any caller local. There were two gaps:

1. **`if` condition.** The condition path did not record the callee's caller-frame barrier, so `set n 1; if {[ginc]} {}; return $n` folded to `return 1`. tclsh prints 2.
2. **Reads.** The barrier covered writes only, so O109 deleted a store a reading callee sees, on every release. `set n 5; set r [gread]; set n 2; return $r` raised `can't read "x"` where tclsh returns 5. `e_compup__dead` is the 8.4 instance of this, where `incr` reads the unset cell.

## Fix

- `UpvarInfo::caller_frame_barrier` now also bars reads and destroys for `has_unresolvable_caller_target`.
- `condition_out_vars` records the barrier the resolved callees' summaries carry. A computed head keeps its condition-local opaque barrier; widening for that too silenced a real W210 (`fp_rbs_20_substituted_command_head_harvests_nothing`).

## Regression test

`opt_keeps_a_local_a_computed_upvar_callee_reaches` covers 7 forms on tclsh 8.4–9.1. It was red first and is green now.

## Post-merge replay

The replay ran from a clean release build of c994f2eb (`postmerge.sh`, `postmerge.log`).

| Check | Result |
|---|---|
| Steward harness (`notes/release-2.2.8/validation/chunk-03-3001/`), all 1,135 fixtures, `full` on 8.4–9.1 | 5,670 MATCH, 5 MISMATCH (was 5,664 / 11 on 7d3c0a8b) |
| Steward harness, the 275 `agg` fixtures, `aggressive` on 8.6/9.1 | 548 MATCH, 2 MISMATCH |
| `e_compup__cond` and `e_compup__dead` | match |
| #3149 replay, 1,400 cells | identical after normalising line numbers and file names |
| C52 witness | folds in 20/25 cells |
| #3168 repros p1–p3 | match tclsh on every release that supports them |
| CLI tests for C345, C331 and C52 | pass |

The only remaining mismatch is `h_qual_caller_write3` (E1, #3169), which is pre-existing.
