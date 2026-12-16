# #940 recheck on `rust` 7bd3ca6637

Steward recheck, 2026-12-16. Fresh debug `tcl` and `tcl-lsp-server` built in a clean detached worktree of `origin/rust` `7bd3ca6637` (mtime 2026-12-16T12:51Z, probe `--require-fresh` reported fresh). CLI is `tcl diag --json` through `.claude/skills/tcl-probe/tcl_probe.py diag --show-suppressed --oracle`, under Tcl 8.4, 8.5, 8.6, 9.0 and 9.1 profiles. LSP is the settled `publishDiagnostics` from `tcl_probe.py lsp diagnostics --settle` with language IDs `tcl8.6` and `tcl9.0`. Positions: CLI `line1:col1`, LSP `line0:col0`.

| Case | Source | CLI (all five profiles) | Settled LSP (8.6, 9.0) | tclsh 8.4–9.1 |
| --- | --- | --- | --- | --- |
| a | [original braced font list](cases/a-font-braced.tcl) | clear | 0 diagnostics | ok |
| b | [explicit `list` control](cases/b-font-list.tcl) | clear | 0 diagnostics | ok |
| c | [unconditional accumulator](cases/c-accum-uncond.tcl) ("works", 2026-10-25) | clear | 0 diagnostics | ok |
| d | [conditional accumulator](cases/d-accum-cond.tcl) ("does not work", 2026-10-25) | **S100 info at 1:1 `'ys' merges string and list at control-flow join`, S100 info at 2:1 for `pts`** | same two S100 at 0:0 and 1:0 | ok, prints `{4 6} {{3 4} {5 6}}` |
| e | [11-04 fixed-count control](cases/e-s102-positive.tcl) | S101 warning at 1:44 (`x` int → `lindex`) | S101 at 0:43 | ok |
| f | [computed integer to `lindex`](cases/f-s100-positive.tcl) | S100 info at 2:14 | — | ok |
| g | [suite S102 positive](cases/g-s102-positive.tcl) | S102 warning at 1:63 | — | ok |
| h | [conditional `lappend`, no loop](cases/h-cond-no-loop.tcl) | clear | — | ok |

## Result

- The original preview report (S100 on `foreach` over a braced literal list) is fixed: case a is clear in CLI and settled LSP, and agrees with the explicit `list` control b.
- The reported S102 on the conditional accumulator is gone, as PR #2561 claimed. **C247:** the same program now draws S100 at the loop-exit join for both accumulators (case d), while the unconditional form (c) and a conditional `lappend` outside a loop (h) stay clear. The empty braced literal `{}` is the same pure braced-list literal that case a treats as a free first conversion, so this is a false positive by the analyser's own rule. The merge comes from `rust/tcl-compiler/src/shimmer/phi.rs` (`'{var}' merges {list} at control-flow join`, the out-of-loop arm). The existing regression `conditional_list_append_940` in `rust/tcl-compiler/src/analyser/diagnostics/release_diagnostic_reports.rs` excludes only S102, so it does not catch this.
- Controls f and g show S100 and S102 still fire for genuine conversions. The 11-04 control e is now reported as S101 rather than S102, at the same position.

#940 stays open. C247 needs an owner in the shimmer phi pass; it is in the Unassigned pool on the board.
