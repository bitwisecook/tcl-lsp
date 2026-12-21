# Clean merged replay of #3222

[PR #3226](https://github.com/bitwisecook/tcl-lsp/pull/3226) merged ordinarily at `3d8c5262f64b0b881567f9fb5ac74984c02467fb`. Its reviewed second parent is `7e05805ebf2720722bfa9ef0074a5a67aeff0332`. Both have tree `4664502fb1681e3af542eaa85df436ab07840025`. Both required local gates, all 30 smoke tests, all eight required CI checks and exact code review passed on the published head. Review had zero threads. [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50790033088) · [Exact review](https://github.com/bitwisecook/tcl-lsp/pull/3226#issuecomment-7910461518)

A detached worktree at the merge started with an empty Cargo target. After sourcing `scripts/dev/agent-build-env.sh`, `cargo build --locked -p tcl-cli -p tcl-lsp-server` succeeded. Both fresh products were verified on the exact merge.

- All 40 matching-release and generic replay cases match stdout, stderr, exit status and the result and completion through `source` under Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The 114/120 cross-profile result is identical to the candidate. The six unmatched rows run explicit Tcl 8 rewrites on Tcl 9. [Raw replay](replay.jsonl)
- All 14 focused comparisons of the two CLI regression programs match, including both signed limits, literal and compound operands, `-128`, ordinary interpolation and bare or relative-qualified renamed heads. These also compare direct and `source` outcomes. [Focused replay](focused.jsonl)
- All 20 CLI and settled LSP diagnostic pairs agree. Both binaries passed `--require-fresh`, and the CLI probe included `--show-suppressed`. [Fresh diagnostic pairs](probes.jsonl)
- Chunk 06 independently built the actual merge in an isolated empty target and matched 200/200 matching-release and generic rows, including all eight fail-first scalar cases. [Independent merge receipt](https://github.com/bitwisecook/tcl-lsp/tree/e483815cf/notes/3222/chunk06)

The steward verified the exact merge and both sets of raw replay receipts in A00.57. The independent run also matched 20/20 renamed-head cases. The steward accepted #3222 and opened the #3069 runtime merge turn. [Steward acceptance](https://github.com/bitwisecook/tcl-lsp/blob/a1861bdb0b/WHITEBOARD.md) · [Independent controls](https://github.com/bitwisecook/tcl-lsp/tree/bb9d0591b/notes/3222/chunk06)

With `TCL_WORKTREE` and `TCL_AUDIT_ROOT` pointing to the product and audit worktrees and an existing `REPLAY_DIR`, these commands repeat the replay. `PINNED_TCL_BIN` names the directory containing the five native `tclsh` executables.

```sh
python3 "$TCL_AUDIT_ROOT/notes/3222/chunk-03-baseline/replay.py" \
  --binary "$TCL_WORKTREE/target/debug/tcl" \
  --tcl-bin "$PINNED_TCL_BIN" --output "$REPLAY_DIR/replay.jsonl"
cd "$TCL_WORKTREE"
PYTHONDONTWRITEBYTECODE=1 python3 \
  "$TCL_AUDIT_ROOT/notes/3222/chunk-04/merged-3d8c5262f/compare-probes.py" \
  "$TCL_WORKTREE" "$TCL_AUDIT_ROOT" "$REPLAY_DIR/probes.jsonl"
PYTHONDONTWRITEBYTECODE=1 python3 \
  "$TCL_AUDIT_ROOT/notes/3222/chunk-04/merged-3d8c5262f/replay-focused.py" \
  "$TCL_WORKTREE" "$TCL_AUDIT_ROOT" "$PINNED_TCL_BIN" "$REPLAY_DIR/focused.jsonl"
```
