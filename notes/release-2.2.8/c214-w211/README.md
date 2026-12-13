# W211 on a store in the caller's frame

The [exact C214 follow-up](exact.tcl) defines `G` with `uplevel 1 {set from 1}`. The [caller-read control](caller-read.tcl) runs `G` and prints the caller's `from` as `1`. The [list form](caller-list.tcl) does the same. An unused local should still draw W211, including a local spelled `from` beside the caller's `from`. Relative level zero exercises the current frame and absolute level zero exercises the global frame.

The existing compiler regression `fp_ds_11_caller_frame_write_is_not_an_enclosing_dead_store` checks W211 and W220 for an equivalent caller-frame write. Commit `4a25ee4670` added that case and three frame controls. It is an ancestor of current `rust`. The regression passed in the #2911 compiler suite. The C226 worktree will replay it on a clean build alongside the exact `G` witness. [Merged frame tests](https://github.com/bitwisecook/tcl-lsp/blob/d3f6e2d34d3cf7c74ff6fb8dd15e606c4c9333a9/rust/tcl-compiler/src/analyser/diagnostics/fp/ds.rs#L603)

The exact witness and seven controls ran on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. All 40 executions exited zero with empty stderr. The exact CLI and settled LSP comparisons are pending a fresh build from `rust` `d3f6e2d34` in the issue worktree. [Tcl results](tcl-results.json)

```sh
"$reference_tclsh" "$fixture"
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$fixture" --tcl-bin "$products/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$fixture" --server-bin "$products/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```

Run the existing compiler controls with `cargo test --locked -p tcl-compiler --lib fp_ds_11`.
