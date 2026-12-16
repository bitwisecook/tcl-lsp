# Independent validation of finished chunks

When a chunk sets `done` or `handing off` after its merges, the steward sends an independent Opus or Sonnet subagent to validate it. The subagent re-runs the recorded repros and controls on a clean build of merged `rust`, adds controls of its own, and checks that the closures and tracker statuses match.

| Chunk | Validator | `rust` | Verdict | Report |
| --- | --- | --- | --- | --- |
| 12 | Sonnet | `3cc1251d` | PASS on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. #2177 (C22 C58 C63 C64): 120 of 120 runtime comparisons match tclsh in TclVM and the standalone runtime, including 30 new controls. C55: 20 of 20. Tcl 9.0.4 and 9.1b0 are not installed. C54 and C206 were not replayed. | [chunk-12](chunk-12/REPORT.md) |
