# P22 native VM search comparison

Matched debug builds from rust 56471ee98. The candidate includes shared release-aware search, UTF-8/ASCII fast paths, and KMP. The later legacy-only streaming change is outside the timings below. The paired process time includes startup and script execution.

| Tcl | Workload | Baseline CPU seconds | Candidate CPU seconds | Change |
| --- | --- | ---: | ---: | ---: |
| 8.6 | tiny-hit-first | 3.184 | 3.140 | -1.4% |
| 8.6 | tiny-hit-last | 3.073 | 3.060 | -0.4% |
| 8.6 | early-and-last-edge-first | 0.395 | 0.298 | -24.5% |
| 8.6 | early-and-last-edge-last | 0.388 | 0.313 | -19.4% |
| 9.0 | tiny-hit-first | 2.969 | 3.122 | +5.1% |
| 9.0 | tiny-hit-last | 2.973 | 2.887 | -2.9% |
| 9.0 | early-and-last-edge-first | 0.391 | 0.317 | -18.9% |
| 9.0 | early-and-last-edge-last | 0.349 | 0.298 | -14.4% |
| 9.0 | repeated-prefix-10000-first | 0.275 | 0.280 | +1.8% |
| 9.0 | repeated-prefix-10000-last | 0.250 | 0.256 | +2.6% |
| 9.0 | repeated-prefix-50000-first | 0.598 | 0.275 | -54.1% |
| 9.0 | repeated-prefix-50000-last | 0.584 | 0.262 | -55.0% |
| 9.0 | repeated-prefix-100000-first | 1.592 | 0.303 | -81.0% |
| 9.0 | repeated-prefix-100000-last | 1.569 | 0.304 | -80.6% |
| 9.0 | repeated-prefix-200000-first | 5.551 | 0.491 | -91.1% |
| 9.0 | repeated-prefix-200000-last | 5.551 | 0.382 | -93.1% |

The five-iteration 200,000-byte repeated-prefix workloads improved substantially. Some short ASCII sample ranges overlap. The Tcl 9 tiny first-hit median rose 5.1%, so the short-input result needs another controlled comparison. The raw sample files also record wall time, min/max, run order and executable hashes.

Correctness replay passed fifteen native VM comparisons of the exact supplementary-character repro, first/last controls and index errors. Three separate regression tests failed on the baseline, then passed with the candidate. A pinned Tcl run of the original and the output of tcl opt matched in all five releases. Tcl 9.0/9.1 folded to literal indices; Tcl 8 retained the non-ASCII expressions.
