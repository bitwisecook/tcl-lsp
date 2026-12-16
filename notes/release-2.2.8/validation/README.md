# Independent validation of finished chunks

When a chunk sets `done` or `handing off` after its merges, the steward sends an independent Opus or Sonnet subagent to validate it. The subagent re-runs the recorded repros and controls on a clean build of merged `rust`, adds controls of its own, and checks that the closures and tracker statuses match.

| Chunk | Validator | `rust` | Verdict | Report |
| --- | --- | --- | --- | --- |
| 12 | Sonnet | `3cc1251d` | PASS on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. #2177 (C22 C58 C63 C64): 120 of 120 runtime comparisons match tclsh in TclVM and the standalone runtime, including 30 new controls. C55: 20 of 20. Tcl 9.0.4 and 9.1b0 are not installed. C54 and C206 were not replayed. | [chunk-12](chunk-12/REPORT.md) |
| 05 | Opus | `3cc1251d` | PASS. 22 audit fixtures run through the CLI on Tcl 8.4–9.1, the settled LSP on 8.6 and 9.0, and all five tclsh. C186, C227 and C229 match every claimed position. Five of six new controls are correct; the sixth is the shape of the deferred C223. The 450 rewrite comparisons were not re-run. | [chunk-05](chunk-05/REPORT.md) |
| 15 | Sonnet | `3cc1251d` | PARTIAL. C86 fixes the external `tclIndex` path: workspace and home indexes keep relative and `~/` paths, replay exits 0 unchanged and 1 when the target changes, and the `report` suite passes 15 of 15. With a position, four raw outside definition URIs remain (C248, #3059). C189 was checked statically only, because there is no X server or VS Code here. The C17 focused test passes. | [chunk-15](chunk-15/REPORT.md) |
