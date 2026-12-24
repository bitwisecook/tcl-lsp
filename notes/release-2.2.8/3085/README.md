# #3085, #3169 and #3287: globals written out of sight of the call (C273, C274, C332, C400)

[PR 3329](https://github.com/bitwisecook/tcl-lsp/pull/3329), merged as `62b1b7eb7` (head `9a199b411`).

**Merged replay:** `replay.py TCL TCLSH_DIR` runs the 20 programs of the three issues, then each `tcl opt` rewrite, on Tcl 8.4 to 9.1 under `standard`, `full` and `aggressive`.

| Build | Runs | Wrong |
| --- | --- | --- |
| `569b1f540` (before) | 279 | 279 |
| `62b1b7eb7` (from-scratch build of the merge) | 279 | 0 |

- **Wider set:** `TCLSH_DIR=… python3 run.py TCL full,standard,aggressive,readability 8.4,8.5,8.6,9.0,9.1` runs the 236 programs in `cases.py`: 4,720 runs, 0 wrong on the merge.
- **Suites on the head:** `tcl-syntax` 613, `tcl-compiler` 10,865 and `tcl-cli` 619 pass. One `tcl-cli` test, `an_operand_that_is_nan_keeps_its_error` (#3360), fails on Tcl 8.4.20: its expectation is wrong there. `make rust-check` passes. `make prep-pr` was not completed; CI passed 32 checks and skipped 16.
- **Review:** Codex found nothing on the head.
- **Still open, outside this PR:** #3293 (reads through a computed name), #3294 (traces installed by a constructed command), #3381 (nested substitutions) and #3340.
- **Issue verification:** [#3085](https://github.com/bitwisecook/tcl-lsp/issues/3085#issuecomment-8014754910), [#3169](https://github.com/bitwisecook/tcl-lsp/issues/3169#issuecomment-8014755208), [#3287](https://github.com/bitwisecook/tcl-lsp/issues/3287#issuecomment-8014755597).
