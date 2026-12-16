# Candidate product replay for #2959

Fresh CLI and settled LSP on `1b39ab5` match all 100 archived expectations.
The 20 inputs ran on Tcl profiles 8.4, 8.5, 8.6, 9.0 and 9.1. CLI and LSP agree
at every source read, and the CLI probe reports zero suppressed W210 rows.
Both original #2117 screenshot fixtures remain clear. Both early-read
controls report W210 on the read. The candidate changes 65 rows across
13 fixtures compared with the fail-first baseline. [Results](candidate.tsv) ·
[Comparison](comparison.log)

The [supplemental exact-range probe](supplemental-ranges.tsv) found the four
expected W210 ranges in all five LSP profiles. All five matching CLI starts
are recorded in that table. The same source is in the
[native supplemental receipt](../native-supplemental/selected-scripts.tcl).

The executable snapshots preserve the build bytes and mtimes. A probe of the
build checkout encountered a newer ignored HTML created during prep-pr, so
the main replay used a separate clean checkout of the exact source at
`1b39ab5` with the preserved binaries. Both probe modes required fresh
binaries. [Freshness](provenance.log) · [Binary hashes](binary-snapshot.txt) ·
[Tracked source provenance](source-snapshot-provenance.txt)

Both local gates and all 15 focused LSP cases passed at `1b39ab5`, including
30 Rust smoke tests in prep-pr. [PR #3066](https://github.com/bitwisecook/tcl-lsp/pull/3066)
merges the disjoint `e48bf4fc` base as `826e469` under Q05.5. This is
candidate evidence. The merged-tree replay is tracked separately.
