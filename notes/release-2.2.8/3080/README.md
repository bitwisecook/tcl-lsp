# #3080 (C269, C270): merged replay of PR #3086

- Merge: PR #3086, merge commit `7dfa1a15892610722bfa96cf975bd976891d71b1` on `rust` (head `cb1c4824`).
- Build: clean worktree at `7dfa1a15`, fresh `target/`, `cargo build -p tcl-cli` (binary mtime 2026-12-17 09:23Z, after the merge commit).
- tclsh: pinned 8.4.20, 8.5, 8.6, 9.0, 9.1.0 from `~/.local/bin`.
- Profiles: readability, standard, full, aggressive, default.

## Results

`run.py` (copied from `validation/chunk-03-2307/run.py`) compares the original and the optimised output (stdout, stderr, exit status) for each fixture in `fx/` x 5 releases x 5 profiles. `run.log` and `results.json` hold the output.

| Fixture | Cells OK | Rewrites seen |
|---|---|---|
| `c269_fallthrough.tcl` (the C269 repro) | 25/25 | none: the store is kept |
| `c269_glob.tcl` | 25/25 | none |
| `c269_regexp_fall.tcl` | 25/25 | none |
| `c270_no_dashdash.tcl` (the C270 repro) | 25/25 | O125 (a legal sink into the `default` arm) |
| `control_dead_store.tcl` | 25/25 | O102, O109, O126 |
| `control_switch_all_arms_write.tcl` | 25/25 | O109 (a store every arm overwrites is still removed) |
| `control_sinking.tcl` | 25/25 | O100, O109 |
| `control_2327_final_store.tcl` | 25/25 | O103, O112 |
| `skippable_condition.tcl` | 10/25 | O109: see below |

In `skippable_condition.tcl`, procedures `p` and `q` (a write on the right of `||`/`&&` in an `if` condition) match in every cell; #3086 fixed that miscompile. Procedure `t` is a probe outside #3080's scope: `set x [expr {$c ? 5 : [set r 2]}]`, a plain `expr` word rather than a condition. It fails in 15 cells (full, aggressive and default). The first parent `c2241595`, built in the same worktree, gives the same output, so this is not a regression. Filed as [#3089](https://github.com/bitwisecook/tcl-lsp/issues/3089) (C276).

## #2307 validator replay

`validation/chunk-03-2307/run.py` with `TCL_BIN` set to the clean `7dfa1a15` binary: `total=555 mismatches=0`. The steward's run on `13bd4b78` had 21 mismatches, all of them C269/C270. Output: `validator-2307-run.log` and `validator-2307-results.json`. The original `validation/chunk-03-2307/results.json` is unchanged.

## Gates on the PR head `cb1c4824`

- `make rust-check` and `make prep-pr`: pass.
- CI: 32 success, 16 skipped.
- Review: clean; all threads resolved.
- Regressions in the PR: `value_transfers_cli_opt` (`OPAQUE_SWITCH_ARM_READS` with 15 cases, `SKIPPABLE_CONDITION_WRITES` with 5 cases), cli `diag_orders_reads_in_a_nested_body_of_an_opaque_switch_arm`, and ssa `nested_opaque_switches_are_analysed_once_each`.
- The #2307 and #2327 regressions are in the same suites and pass.
