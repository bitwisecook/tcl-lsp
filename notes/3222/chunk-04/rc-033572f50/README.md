# Optimiser guard on the last runtime merge

A detached worktree with an empty target built `tcl-cli` at `033572f50c298ed5e0fb90f63aa8b43221aa874e` after sourcing `scripts/dev/agent-build-env.sh`. The same commit is the actual #3220 merge and the end of the ordered runtime queue. The steward tracks the final RC on that base.

- C231 matches all 70 matching-release and generic rows, and 192/210 across the full profile matrix. [Replay](c231.jsonl) · [Fresh CLI](c231-fresh.json)
- #3222 matches all 40 matching-release and generic rows, and 114/120 across the full profile matrix. [Replay](3222.jsonl) · [Fresh CLI](3222-fresh.json)

The remaining cross-profile rows retain the documented differences from the original clean merged replays. Both scoped replays compare stdout, stderr, exit status and completion and result through `source` on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Each fresh CLI report passed `--require-fresh --show-suppressed` on all five release profiles.

Repeat with the checked-in runners under `notes/2933/chunk-04/c231/replay.py` and `notes/3222/chunk-03-baseline/replay.py`, passing the clean CLI as `--binary`, the pinned wrappers directory as `--tcl-bin` and an output path as `--output`.
