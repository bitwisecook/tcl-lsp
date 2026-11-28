# Uncommitted work from earlier worktrees, saved 28 November 2026

Earlier subagents left uncommitted changes in their worktrees and in two stashes. All of it is based on commit `700ceb61f7` from 25 November 2026. None of it was on the remote, so each set is saved here as a patch. Nothing was lost.

None of these patches has been checked. Some of their work may since have landed on `work` in another form: for example, the 210 channel-handler types exist on `work` but the completion and hover parts do not. Check each one against current `work` before reusing it. A patch probably won't apply cleanly to today's tree, so apply it on a branch made at `700ceb61f7` (`git apply --3way`) and port what's still wanted.

| Patch | From | Files | Likely plan items |
|---|---|---|---|
| `item-185.patch` | worktree `tcl-lsp-185` (branch `work-185`) | 18 | 185: release rosters, `tcl_unsupported_internals`, bootstrap |
| `item-210.patch` | worktree `tcl-lsp-210` (branch `work-210`) | 16 | 210: channel-handler completion, hover and W214 |
| `ratchet-86-80-200.patch` | worktree `tcl-lsp-ratchet` | 3 | 86, 80, 200: `xtask matcher-counts` ratchet |
| `release-tables.patch` | worktree `wt-rel` | 88 | release-table and release-policy facts (`ownership/release-tables.tsv`) |
| `stash-s245-mine.patch` | stash `s245-mine` (branch `work-245`) | 12 | 245 |
| `stash-700ceb61-wip.patch` | an unnamed stash on `700ceb61` | 14 | an unknown compiler fix (`signature_scan`, `registry_invocation`) |

Once a patch is ported or rejected, delete it here and record the decision on its plan item.
