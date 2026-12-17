# Chunk 02 clean merged W210 replay

[PR #3130](https://github.com/bitwisecook/tcl-lsp/pull/3130) landed on `rust` as `ed81f841d2ff807f512ce9988d56e0c0d0c5cf63`. The isolated worktree built the CLI and LSP server from an empty target before replay. Product probes used `--require-fresh`, and LSP probes waited for settled diagnostics. The binary hashes and all eight required checks from [CI run 50177347344](https://github.com/bitwisecook/tcl-lsp/actions/runs/50177347344) at the reviewed PR head `7739c23bc82d5e7b7d52fac5d7d79141e3e2ec7e` are archived here.

| Replay | Result |
| --- | --- |
| #3121, #3122 and #3123 | 150 CLI/settled LSP pairs and 150 pinned executions across Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 |
| Independent validator fixtures | 477 CLI fixtures on Tcl 8.6, all 60 baseline false warnings clear |
| Tcllib 2.0 | All seven reported warning names clear |
| #3092 | 280 CLI rows and 56 settled LSP pairs match the archive, including all 85 C213 anchors and the recorded C33 coarse array anchor. All 340 pinned outcomes match. |
| #3096 | All 38 product pairs and 95 pinned outcomes match the archive |
| #3113 | All 305 product pairs and 305 pinned outcomes match, including the 100 #3066 comparisons |

The #3121 early and same-command missing index reads retain their exact anchors. The #3122 read-before-write, unmatched or rebound regexp, unrelated missing variable and trace controls retain their expected results. The #3123 missing channel control warns at CLI 4:28 and settled LSP 3:27 on the three releases supporting the callback fixture. The Tcl 8.4 native outcome for an uninitialised `incr` and the adjacent Tcllib `test` and `test1` array warnings retain their prior behaviour.

The replay scripts record paths for the isolated worktree, pinned Tcl builds and validator fixtures. The 30 minimised inputs, including controls, are under `fixtures/`. The 477 generated cases are in the original [validator fixtures](../../../release-2.2.8/validation/chunk-02-2954-2658/).
