# Chunk 07 handoff

C242 merged as [PR #3061](https://github.com/bitwisecook/tcl-lsp/pull/3061) at `e77f5a89bcf1e911582c102d67c0fa2f3518fbc6`. All eight required checks and exact-head review passed. A clean merge build verified C242 and C6 and reproduced all 24 navigation requests for C202, C203, C209 and C210. #2992 stays open for those four findings. [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2992#issuecomment-7842063838) · [Clean merge receipts](../merged-c242/README.md) · [Residual fixtures and receipts](../residuals/README.md)

The standalone runtime and Wasmtime prerequisites also merged and passed clean replay. [#3182 receipt](../merged-runtime/README.md) · [#3187 receipt](../wasmtime-prerequisite/README.md)

## Repeat the merged verification

1. In a separate worktree on the actual merge SHA, start with an empty Cargo target. Activate the repository's Rust toolchain and prepare the eight pinned Tcl references. The current pins are Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The archive pins are 8.6.16, 9.0.4 and 9.1b0. In the original Cloud workspace, `/workspace/tcl-lsp-07-native/tmp/native-replay` holds the eight pinned interpreters.
2. Run `replay-merge.sh` from the clean merged product worktree, passing the full merge SHA and the native replay directory. It checks the clean checkout and empty target, builds both native products, requires fresh binaries in `tcl_probe.py` and records results under `tmp/chunk07/merged`.
3. Run `../residuals/run-lsp.sh` from the merged worktree with the fresh `target/debug/tcl-lsp-server`, `tcl9.0` and a capture directory to repeat the navigation handoff requests.

## Rebuild the native references elsewhere

Use a full product clone with the audit history fetched, so the earlier audit checkpoint and historical reference manifest named by `prepare.sh` are available. From the clean product worktree, copy `../native/prepare.sh`, `../native/replay.sh` and their fixture from this audit bundle into `tmp/native-replay/`. Run `bash tmp/native-replay/prepare.sh` there. This creates the `current` and `archive` reference layout the replay expects. The scripts validate the actual Tcl patchlevels. [Pin provenance](../native/receipt.md)

```bash
# Run from the clean merged product worktree. Set bundle to this audit handoff directory.
set -o pipefail
bash "$bundle/replay-merge.sh" "$merge_sha" "$native_replay_dir" 2>&1 | tee /tmp/chunk07-merge-replay.log
```

The portable launcher passed on the actual merge from an empty Cargo target. [Merged verification](../merged-c242/README.md)
