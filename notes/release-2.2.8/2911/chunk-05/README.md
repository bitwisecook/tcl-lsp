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
