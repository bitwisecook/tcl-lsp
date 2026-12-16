# Child interpreter review baseline

Independent debug binaries built at PR #2927 head `c46b28643` reproduce the two open review findings. Fresh `tcl-probe` on Tcl 9.0 gives W140 at CLI 1:79 and settled LSP 0:78 for the array-index creation. Ordered deletion gives W140 at CLI 1:88 and settled LSP 0:87. The [array-index fixture](../target-order/array-exact.tcl) prints `ok` and `1`. The [ordered deletion fixture](../target-order/delete-exact.tcl) prints `1`.

`make ensure-tcl-deps` provisioned Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. All five agree on the [90 native executions](native.json) over the ten earlier target-order fixtures and eight additional controls. An index command runs before the enclosing array-element read. A failed nested read stops a later index command. An empty path, a missing path and a path destroyed by deleting its parent each stop deletion before the final target.

The new LSP regression failed first on the array-index fixture, with W140 at 0:78–0:83. The compiler tests also assert agreement between whole-file and per-item analysis. The work branch preserves `c46b28643` and merges `rust` at `2ecf049ad`. [Candidate branch](https://github.com/bitwisecook/tcl-lsp/tree/codex/2.2.8-05-2911) [PR #2927](https://github.com/bitwisecook/tcl-lsp/pull/2927)

```sh
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$fixture" --dialect tcl9.0 --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$fixture" --language-id tcl9.0 --settle --require-fresh --json
cargo test --locked -p tcl-lsp-server --test e2e \
  diagnostics::w140_preserves_child_interpreters_after_protected_substitutions_2911 -- --exact
```

## Candidate replay

The fix-forward at `54554379f`, including `rust` `e0ab8f2b7`, agrees across all 245 fresh CLI and settled LSP pairs on Tcl 8.4–9.1. All 115 checks of the original report, the array-index and target-order reports, and their controls match the expected W140. The [binary hashes](candidate-binaries.sha256) identify the products used in the [comparison table](candidate.json).

The original report gives W140 at CLI 1:13, 2:20 and 3:19 and settled LSP 0:12, 1:19 and 2:18. Both exact review false warnings are clear. The array-index deletion now warns at CLI 1:103 and LSP 0:102. Deleting the child first warns at CLI 1:88 and LSP 0:87, even when the subsequent target causes a caught error.

The scanner reports index commands and nested reads in source execution order. The analyser consumes the registry's ordered deletion targets and requires proof of a successful lookup before committing the next target's deletion. The 19 targeted compiler tests passed at `5dd696dd5`, before the registry ledger regeneration and lint corrections.

The three C223 controls and the C225 computed-list control still show the documented outcomes on all five profiles. The steward agreed to defer C223 and C225 and keep #2911 open for those follow-ups. [Whiteboard decisions](https://github.com/bitwisecook/tcl-lsp/blob/coord/whiteboard/WHITEBOARD.md#decisions-steward-and-maintainer-only)

Each of the 18 target-order fixtures was rewritten for each of the five Tcl profiles and executed on all five pinned Tcl shells. All 450 comparisons preserved stdout, stderr, Tcl completion and result, and exit status. [Rewrite comparisons](candidate-rewrites.json)

## PR head replay

Fresh CLI and LSP binaries at `10960550d7754ba094352b669be9233248800a65` repeated the [245 comparison rows](candidate.json) byte for byte, including all 115 exact and target-order pairs. The direct settled `tcl_probe.py` runs on both review scripts also give zero W140 diagnostics. The [PR head binary hashes](pr-head-binaries.sha256) identify the fresh build. `make rust-check` and `make prep-pr NPROC=4` passed on this head, including all 30 smoke tests.

Run the comparison matrix from the product checkout after building `tcl` and `tcl-lsp-server`. `TCL_LSP_TCL_BIN_DIR` points to the pinned `tclsh8.4`, `tclsh8.5`, `tclsh8.6`, `tclsh9.0` and `tclsh9.1` wrappers from `make ensure-tcl-deps`. `receipt` points to this audit directory and `results` to a writable output directory.

```sh
python3 "$receipt/replay.py" "$results" --rewrites
python3 "$receipt/check-replay.py" "$results"
```

The full touched-crate run at the PR head covered the compiler, lexer, syntax, registry and LSP server. It reported 16,137 passes, 13 existing ignores and seven failures. Six failures came from Wasmtime trying to write its cache to the read-only home directory. Both affected test targets passed all 50 tests with Wasmtime's `cache-config` pointing to the workspace. The LSP startup-persistence test timed out waiting for the workspace-restored message during the full run and passed twice on retry with the exact same test executable and server build. The combined verification covers 16,144 passing tests including all 19 focused compiler regressions and both original and new W140 LSP tests.

## Merged replay

PR #2927 merged at `rust` `3cc1251deedde14edd4d6719ba40f47940fcc28e` after all eight required CI checks and clean review on `142152217a8a766921558754137feb9239e62ba0`. [CI run](https://github.com/bitwisecook/tcl-lsp/actions/runs/49843338951) [Review](https://github.com/bitwisecook/tcl-lsp/pull/2927#issuecomment-7777645679)

A clean build of that merge repeated all 245 fresh CLI and settled LSP pairs on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, including 115 exact and target-order pairs. The original C186 warning locations remain CLI 1:13, 2:20 and 3:19 and settled LSP 0:12, 1:19 and 2:18. Both exact review false warnings are absent and both deletion controls still warn. The full [diagnostic matrix](candidate.json) and all 450 [rewrite comparisons](candidate-rewrites.json) match the earlier matrix byte for byte. The [merged binary hashes](merged-binaries.sha256) identify the fresh build.

C186, C227 and C229 are verified complete. #2911 stays open for the steward-approved deferrals. C223 still needs proof of definite procedure execution and deletion ordering. C225 still needs the runtime list value and source mapping for the selected script. [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2911#issuecomment-7778311017)
