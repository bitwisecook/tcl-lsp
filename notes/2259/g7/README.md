# #2259 — group 7

Owner: group 7 agent. Worktree /home/user/wt-2259, branch g7-2259 on rust c15ee09e0. Draft: draft-report.md, reconcile.md, draft.patch.

## Build hygiene (2026-12-09)

The shared build tree came from wt-2268, and the draft's files (mtime 04:00:59) were older than wt-2268's 05:xx artifacts. Cargo's mtime fingerprint therefore reused wt-2268 units: the first `cargo test -p tcl-lsp-core --lib` ran a wt-2268 test binary that lacked the new tests, and the first fix server flapped. Fixed by touching every file that differs between the two worktrees, then rebuilding (the whole chain recompiled from wt-2259). Every move now goes through scratchpad move-tree.sh, which touches the differing files.

## Red/green through product surfaces

- Rename (probe-rename-decl.txt): a computed `upvar #0 $v local` / `upvar 1 $v local` in the declaring document. On base the rename goes ahead, rewriting only the declaration and `$::mypkg::version`, so `p ::mypkg::version` would fail with `can't read "local"`. With the fix it refuses. `namespace upvar ::mypkg $v local` already refused through the alias index.
- Semantic tokens (probe-tokens.txt, repros/tokens.tcl, lsp_client.py semantic-tokens): a literal otherVar is `string` on base (`version`, `other`) and `::mypkg::version` is `namespace`; with the fix all are `variable` with no declaration modifier.
- Out of scope, unchanged (probe-rename-separate.txt): a computed name in a document that neither mentions the namespace nor aliases the cell is not a rename candidate, for `set $v` and `upvar #0 $v` alike, on base and fix.

## Goldens

`cargo xtask pack-goldens`: upvar.snap spec digest 605e382c8ea1cc11 -> 46ab1d7426dbbbbf. `UPDATE_REFERENCE=1 cargo test -p tcl-spec-studio --test reference_doc` passed with no change, so the hand-edited fields.md matches. `cargo xtask registry-axes --check` OK.

## Finding

C193: the server-path dominating-constant narrowing flaps (repros/narrowing-flap).
