# Validation: #3183 (#3168 C331), merged as 7d3c0a8b, compared with base e77f5a89

Validator: Opus. The steward hand-verified both findings against tclsh 8.6 and 9.1, using `tcl opt --profile full` on merged and on b1051336.

**Verdict: PARTIAL.** The PR's tests pass 62/62. The validator ran 85 fixtures, 367 cells across tclsh 8.4–9.1.
- 15 cells that were wrong on base now match tclsh.
- There are no regressions from #3183 and no lost legal folds (8/8 still fold).
- 18 cells are still wrong, all equally wrong on base:
  - 14 are a #3149 regression through `tailcall`, filed as #3191 (C348).
  - 4 are older, filed as #3190 (C349).

## Findings
- **#3191 (C348), since #3149.** `proc t {} {tailcall global n}` makes the link in the caller's frame, but the caller's `return $n` is still folded. The same goes for `tailcall upvar #0`, `tailcall variable`, `tailcall lk` (where `lk` uses `uplevel 1 {global n}`) and `tailcall {*}`.
- **#3190 (C349), older.** A callee's `upvar 1` write reached through `tailcall`, and `tailcall namespace upvar`.

**`runtime/rust` parity:** not applicable, because no test vector was added.
