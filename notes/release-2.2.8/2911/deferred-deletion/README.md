# W140 after analysing a deferred interpreter deletion

The [reported script](exact.tcl) creates `child` at load time and defines `Reset` without calling it. It prints `1` on every pinned Tcl release. Both fresh products at `fe81edb5f` report W140 at the final eval, at CLI 1:112 and settled LSP 0:111. Both products also warn when the uncalled deletion is a standalone command followed by re-creation. Removing the re-creation leaves a CLI-only false warning in the uncalled form. [Review finding](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4904815215) [Fresh PR-head positions](pr-head.tsv) [45 Tcl reference runs](tcl-results.json)

A deletion that runs at load time raises on the final eval and both products warn. A sibling procedure that reads the live child and a call to `Reset` that re-creates it both print `1` and stay quiet.

C223 records three further cases that raise after a deletion executes in a called procedure. The direct caller case currently warns only in CLI. The read within the deleting procedure and the procedure-local creation case are quiet on both surfaces. The existing procedure-run fact records when a call may run. These cases need a proof that the deletion definitely runs before the eval.

```sh
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$path" --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$path" --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"tclsh$release" "$fixture"
cargo test --locked -p tcl-compiler --lib w140_deferred_deletion_preserves_a_load_time_child_2911
```

## Regression

The new compiler test failed on the reported program before the handler changed. It found W140 on line 1 and expected no finding. The additional assertions cover an uncalled standalone deletion, an uncalled deletion without re-creation, a called reset, a sibling procedure read and a load-time deletion.

The handler now retains the recorded load-time child while analysing a deferred deletion. All nine W140 regressions passed. Fresh CLI and settled LSP at candidate `b83cc0868` agree with Tcl in all 30 comparisons for the reported program and its five related controls. All 330 earlier comparisons also passed. Both surfaces are quiet in the 15 C223 comparisons where Tcl raises. [Candidate positions](candidate.tsv)

## Workspace recovery

The workspace reset while `make rust-check` was running. Commit `326cef19d` restores the [same source and test diff](candidate.patch). Before the reset, the compiler, registry and language-server suites passed with 10,723, 1,487 and 2,553 tests respectively. All 45 native Tcl runs reproduced after restoring the interpreters. Both pre-PR gates passed on the restored commit, including all 30 smoke tests. The gate-built binaries exactly repeated all 45 saved diagnostic comparisons and their Tcl outcomes. [Binary checksums](candidate-binaries.sha256) [Review reply](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4905254600) [Re-review request](https://github.com/bitwisecook/tcl-lsp/pull/2927#issuecomment-7676781071)

The full gate-built replay also repeated the 330 earlier comparisons. The 360 report and control comparisons match Tcl. The 15 C223 comparisons retain their recorded results. All 385 native executions match the saved Tcl results. [Full comparison matrix](recovered-comparisons.tsv)

From the product worktree, replay the saved comparison matrix after a fresh build.

```sh
python3 "$evidence_dir/replay.py" "$products" "$reference_bin_dir" "$results"
```
