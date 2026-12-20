# #3198 / C351 — ancestor frame effects through `tailcall`

The regression-only head `b6adc39d3` was built over `rust` `fdeecbe76` in an isolated worktree. The first `full` witness was red: Tcl 8.6.18 printed `7`, while the optimised procedure became `proc r {} {set n 1; q; return 1}` and printed `1`. `return [tailcall …]` also folded incorrectly on the baseline. The `selected-frame` fixture already kept the read. See `fail-first.log`.

Independent review found a selected-frame case that still failed on the first candidate: the direct `::tailcall` inside `uplevel 1` printed `9` before optimisation and `1` afterwards. See `fail-first-selected-frame.log`. There is also a selected-frame alias in a substitution that reads an earlier store.

On `f39b27fc8`, the relative alias still loses the store through O109, both with a global `::tc` and with `::room::tc` selected by the caller’s namespace. Tcl 8.6.18 printed `5` then `2` for both originals; the `full` rewrite removed `set n 5`.

The fixtures also cover a tailcalled user procedure, a link through `upvar`, a deeper relative level, a read that keeps an earlier store live, and a procedure call with no external frame effects.

```bash
source scripts/dev/agent-build-env.sh
make ensure-tcl-deps
cargo test --locked -p tcl-cli --test value_transfers_cli_opt opt_keeps_ancestor_stores_and_reads_across_tailcalls -- --nocapture
```

Pass the worktree's freshly built CLI and the manifest Tcl bin directory to the audit replay script. It checks the exact patch levels, all five optimisation profiles, and the original versus rewritten exit status, stdout, stderr and Tcl completion code/result. Tcl 8.4 and 8.5 are pre-`tailcall` controls. The script normalises line numbers in error traces.

```bash
python3 notes/3198/chunk03/replay.py "$TCL_BIN" "$TCL_LSP_TCL_BIN_DIR" --batch notes/3198/chunk03/repros/*.tcl
```

The exact head `ff00c2ad7` passed the focused CLI test (10 Tcl programs × three releases supporting `tailcall` × two profiles). The independent static review found no blockers on the exact commit. The CLI diagnostic probe verified the matching build on all five dialects. The 8.6.18 selected-frame checks also matched `5`, `2` separately for the absolute, global-relative and namespace-local alias fixtures.

The exact-head batch replay matched **675/675** comparisons (12 C351 fixtures and controls, 8 archived C348/C349 tailcall fixtures, and 7 archived #3001 fixtures × five pinned Tcl versions × five profiles). The same script path was used for the native runs, and the runner compared stdout, stderr, exit status and Tcl completion code/result.

`make rust-check` and `make prep-pr` exited successfully on `ff00c2ad7`. The smoke suite reported 30 passes and zero failures. [PR #3215](https://github.com/bitwisecook/tcl-lsp/pull/3215) is based on `fdeecbe76` and leaves #3198 open for the clean merge replay.

All eight required checks passed on `ff00c2ad7` ([first run](https://github.com/bitwisecook/tcl-lsp/actions/runs/50624137121)). The ordinary sync to `rust` `602becf29` produced `ec9c6a626`. All three candidate paths are identical, the registry ledger matches the new base, and the local gates carry forward under Q05.5. The focused CLI regression, the five-dialect fresh probe and all **675/675** differential comparisons passed again on `ec9c6a626`. Exact code review had no findings. [Current CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50631954307).

[PR #3215](https://github.com/bitwisecook/tcl-lsp/pull/3215) merged into `rust` at `db753102c6b9540714e45bca75ae9c82847bd536` after all eight required checks passed and exact code review was clean on `ec9c6a626`, with no review threads. In a fresh detached worktree of the merge, `cargo build --locked -p tcl-cli --bin tcl` produced the debug CLI. `tcl_probe.py diag --require-fresh` checked it on all five dialects. The [merged replay](merged-db753102c/) matched **675/675** of the original/rewrite comparisons across Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 and all five profiles. This compares stdout, stderr, exit status and the Tcl `source` completion code and result, with error-trace line numbers normalised.
