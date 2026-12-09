# #2268 — group 7 (2026-12-09)

## Archived draft review

The draft is in draft-report.md, written by the group 7 subagent on 2026-12-08 and not compiled at the time.
- Scope: `scan_var_read_role_names` (var_refs.rs) spells pieces with `segmenter::word_piece`, plus a unit test and a cli test.
- Base: the draft was written on a44291bb2 and fast-forwarded with `git merge --ff-only --autostash` onto
  248d78d25, then onto c15ee09e0. Both applied cleanly.
- Test status: the draft was never built or run. It is built and run below.

## Baseline (origin/rust c15ee09e0, `ci` build tcl-ci-base-2415 — the same base)

`tcl_probe.py diag --show-suppressed --dialect tcl8.6 --dialect tcl9.0 --tcl-bin tcl-ci-base-2415 repros/*.tcl`
(probe-diag-base-c15ee09e0.txt) reports W211 `Variable 'a(x)' is set but never used` at 1:18 on six shapes,
under both dialects. These are false, because the read uses `a(x)` when `k` is `x`:
- ie-if, ie-puts and ie-return (`info exists a($k)` in if, puts and return);
- ie-braced (`a(${k})`);
- ie-cmdkey (`a([lindex x 0])`);
- set-read (`[set a($k)]`).

The control ctl-literal-y (`info exists a(y)`) reports a correct W211 at 1:17. The shapes `$a($k)`,
`set v $a($k)`, `array get/names/size` and `parray` are already silent.

`pair.py --tcl tcl-ci-base-2415 repros/*.tcl` gives 65/65 SAME (pairs-base-c15ee09e0.txt). O109/O126 keep the
store on base, so the defect is the diagnostic alone, and red-first goes through `tcl diag`.
