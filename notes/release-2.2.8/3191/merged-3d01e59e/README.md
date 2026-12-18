# #3191 (C348) and #3190 (C349): post-merge verification on `rust` 3d01e59e

PR #3195 was merged into `rust` at 3d01e59e on 2026-12-18 under Q10.2. Its head was edc57a8b.

## Defect

`tailcall` runs its command in the caller's frame. Inside a known callee, a `tailcall` of a linking command therefore links the **caller's** local. The linking commands covered are `global`, `upvar`, `variable`, a proc doing `uplevel 1 {global n}`, and `{*}[list lk]`; this is C348, a regression from #3149's C52 narrowing. A callee reached through `tailcall` that does `upvar 1` or `namespace upvar` writes the caller's local; this is C349, which is older. In both cases `tcl opt` folded the caller's later read (O100). For example, `return $n` became `return 1` where tclsh prints 2 or 7.

## Fix

The fix is in `upvar_info.rs` `walk_stmt`. When a known callee runs a command whose registry traits include `REPLACES_FRAME` (`tailcall`), its frame summary marks the caller frame opaque for both reads and writes. The check applies with and without resolved bindings. One mechanism covers C348's links and C349's writes.

## Regression test

`opt_keeps_a_local_a_tailcalling_callee_reaches` covers 6 forms on tclsh 8.6–9.1. It was red first and is green now.

## Post-merge replay

The replay ran from a clean release build of 3d01e59e. The script is `postmerge.sh`; its output is `postmerge.log`.

| Check | Result |
|---|---|
| Steward harness (`notes/release-2.2.8/validation/chunk-03-3001/`): all 1,135 fixtures, `full` on 8.4–9.1 | 5,670 MATCH, 5 MISMATCH (unchanged from c994f2eb) |
| Steward harness: the 275 `agg` fixtures, `aggressive` on 8.6/9.1 | 548 MATCH, 2 MISMATCH |
| #3149 replay, 1,400 cells | identical after normalising line numbers and file names |
| C52 witness | folds in 20/25 cells |
| `repros/` (every form in #3191 and #3190, 8 scripts on 8.4–9.1) | 40/40 match tclsh (8.4/8.5 have no `tailcall`, so both sides fail the same way) |
| CLI tests for C348/C349, C345, C331 and C52 | 4/4 pass |

The only remaining mismatch is `h_qual_caller_write3` (E1, #3169), which was already there before this change.

The `namespace upvar` repro links first and then writes through `::ns::v`. The order given in the issue (`set n 1` before the link) errors in tclsh with `variable "n" already exists`.
