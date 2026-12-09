
## Corpus (2118 files; ci builds of 6ece234d3 with and without 9baa7fa42)

`corpus.py tcl-ci-base-2216 tcl-ci-fix-2216` (resumed with `--start 400` after a container restart) followed by
`ws_only.py`. Summary (corpus-summary.json): diag_differs=0, opt_differs=63.

- ws_only.py (corpus-ws-only.txt): `ws-only=61 other=2`. In those 61 files the fixed output is the base output
  minus whitespace-only lines.
- The 2 others follow from the wider span. Both keep behaviour:
  - textutil/build/alternates/bench/stats-tables.tcl: base `line_delete_span` took the blanks around a statement
    sharing its line, so the coupled O109 now leaves ` ;# number of codepoints` instead of `;# number of
    codepoints`. Minimised as min-stats-tables.tcl.
  - textutil/patch.tcl: O126's line range now overlaps O119's deletion of the previous `set` (which runs to the
    next statement), so the O119 group wins: `lassign {false false 1} fail already_applied hunknr`. Base
    removed `set already_applied false` and left a `\t` line. Minimised as min-patch-tcl.tcl.
  - `pair.py --tcl tcl-ci-fix-2216` on both minimised programs: 10/10 SAME.
- The disk filled during files 400–800. `recheck.py` reran them through the fix build
  (corpus-recheck-400-800.txt; 400 checked). The only stderr was the `diagnostics=N across 1 input(s)` summary
  (exit 0/1), and `tcl opt` was clean.
- The PR body now says the shared-line span differs from base for the coupled O109 and the O127 callers. The
  corpus comment is https://github.com/bitwisecook/tcl-lsp/pull/2860#issuecomment-7540675902.
