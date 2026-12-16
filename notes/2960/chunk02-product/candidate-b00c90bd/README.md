# C10 candidate at b00c90bd

All ten reference comparisons match across the five pinned shells. Fresh CLI and settled LSP agree on all ten profile/fixture pairs. The original `a0.tcl` stays clear. The original `a3.tcl` warns on `$msg` at CLI 18:12 and zero-based LSP 17:11. There are zero suppressed W210 rows.

Both `make rust-check` and `make prep-pr` passed on this revision. Prep ran all 30 smoke tests. The separate proof review identified a duplicate-formal control. It is handled on a later revision.
