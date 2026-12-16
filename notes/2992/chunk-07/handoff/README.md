# Chunk 07 handoff

C242 is on [PR #3061](https://github.com/bitwisecook/tcl-lsp/pull/3061) at `ad7f5eee6214d8ae1a970a5958de839d6930f569`. The main and review branches both point there. The last synced `rust` commit is `d2c967d87e4924da2dbe7a0afcb454593d37517d`. Both local gates passed at `a096e6d20252d4606184720ea5b85f632dcefc67`, including 30 Rust smokes, before the disjoint #3058 sync under Q05.5. Fresh products on the public head passed all 17 CLI and settled LSP pairs. Exact-head review completed with zero unresolved findings or threads. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49900402283) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3061#issuecomment-7780647681) · [Candidate receipts](../README.md#substitution-setter-review-control)

The operator requested a handoff while CI was running. C242 still needs the merge and the clean merge replay. C6 passed on the candidate containing merged #2811. All 24 C202, C203, C209 and C210 LSP requests reproduced their earlier handoff results on the public head. [Residual fixtures and receipts](../residuals/README.md)

## Resume the release item

1. Read section 07 of the coordination board. Confirm current `rust`, the exact PR head, all required checks, and zero unresolved review threads. Follow Q05.4 and Q05.5 if `rust` advanced. Merge through the ordinary GitHub merge once eligible.
2. In a separate worktree on the actual merge SHA, start with an empty Cargo target. Activate the repository's Rust toolchain and prepare the eight pinned Tcl references. The current channel pins are Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The archived pins are 8.6.16, 9.0.4 and 9.1b0. If the Cloud workspace is still available, `/workspace/tcl-lsp-07-native/tmp/native-replay` already has all eight references and `/workspace/tcl-lsp-07-replay` has the dependencies staged for a clean product build.
3. Run `replay-merge.sh` from the clean merged product worktree, passing the full merge SHA and the native replay directory. It sources the worktree build environment and checks the checkout and empty target directory. It builds both native products, requires fresh binaries in `tcl_probe.py`, checks the exact positions, runs the 13 control pairs, applies the C6 LSP rename edits and reruns the pinned Tcl witnesses. Receipts appear at `tmp/chunk07/merged`.
4. Post the clean verification on #2992 using the template in this directory. Keep #2992 open for the four residual findings. Archive the merged receipts under `notes/2992/chunk-07/merged-c242/`, run `finalize-tracker.py` from the audit checkout with the merge SHA, issue-comment URL and PR number, then run `python3 render-todo.py`. Record the merge and replay on the board and notify the steward.

## Rebuild the native references elsewhere

Use a full product clone with the audit history fetched, so the earlier audit checkpoint and historical reference manifest named by `prepare.sh` are available. From the clean product worktree, copy `../native/prepare.sh`, `../native/replay.sh` and their fixture from this audit bundle into `tmp/native-replay/`. Run `bash tmp/native-replay/prepare.sh` there. This creates the `current` and `archive` reference layout the replay expects. The scripts validate the actual Tcl patchlevels. [Pin provenance](../native/receipt.md)

```bash
# Run from the clean merged product worktree. Set bundle to this audit handoff directory.
set -o pipefail
bash "$bundle/replay-merge.sh" "$merge_sha" "$native_replay_dir" 2>&1 | tee /tmp/chunk07-merge-replay.log
```

The copied portable launcher passed shell syntax validation, the Python helpers parsed, and the exact fixture matches the audit witness byte-for-byte. The clean merge replay is pending.
