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

## per_item graft (2026-12-09)

The first suite run failed `analyser::per_item::tests::a_caller_frame_upvar_defines_no_global_cell` (per_item != analyse). The whole-file walk records the VarCell site `$d` of `upvar 1 $d dst` in `dynamic_variable_names`, but the per-item graft never merged `dynamic_variable_names` from isolated body passes. That gap predates #2259 (any proc-body `set $n` was dropped too) and is the cause of C193. The fix: `per_item.rs` merges, shifts and name-fixes `dynamic_variable_names` like `qualified_var_refs`, with the new test `a_body_computed_variable_name_survives_the_graft`. Per_item: 60 passed.

Through the server (fix + graft, 6 runs each): var-u4 (doc example `set n other; set $n 2` in ::ns) allows 6/6, where base refused 15/16; decl-proven (`set n other; upvar #0 $n local`) allows 6/6; var-u1 allows 6/6. decl-upvar0 (parameter-fed `upvar #0 $v`) refused 35/36. The one allowed run is the pre-existing index race (C194; on base one run in six edits only b.tcl). `--settle` is diagnostics-only, so rename probes cannot wait for the index.

## PR (2026-12-09)

- Commit 546067f5e on c15ee09e0. PR #2887 (claude/group7-2259), subscribed.
- Suites: registry 1471, compiler 10530, lsp-core 3715, lsp-server 2483, cli 354, spec-studio 342, all passing. spectcl: 482 passed and 1 failed (C191). rust-check and prep-pr exit=0 (`gates.txt`).
- `repros/w211-unchanged.tcl`: a computed `upvar 1 $name v` / `namespace upvar $ns $name w` site does not silence W211 in its proc (same on base and fix).
- Corpus: ci fix build running; base = tcl-ci-base-2268 (c15ee09e0).

## Codex P2 on 546067f5e (per_item.rs:1039): stale constant after `append`

`repros/cx-append`: a.tcl `namespace eval ::ns { variable v 1 }; proc p {} { set n ::ns::; append n v; set $n 2 }`, b.tcl `puts $::ns::v`. tclsh 8.4.20–9.1.0 run `tclsh-proof.tcl` and print `2 3`: `append` and a `foreach` over a computed list both reach `::ns::v`.

Base tcl-lsp-server (c15ee09e0), `tcl_probe.py lsp rename cx-append/b.tcl --at v --new-name w`:
- with `--also-open a.tcl`: refuses 3/3;
- with a.tcl left to the workspace index: renames in 2/3 runs (2 locations), refuses in 1/3.

So base already resolves `$n` to the stale `::ns::` in the full analysis. The PR's graft brings that resolution to an open document as well. Cause: only `set`-style value writes update or clear `const_strings` (handlers.rs `bind_value_word_assignment`); the role binder (`handle_var_binding_command`, `define_vars_from_list`) binds `append`/`lappend`/`incr`/`gets`/loop variables without clearing. Fix: clear the bound name's constant there (it runs before `set`'s own binding, so `set n v` still records its constant). Scope aliases need nothing: an alias over a local that holds a value is a Tcl error (`variable "n" already exists`). Test: `rename_safety::tests::tp_a_constant_a_later_write_replaced_still_refuses`.

## Follow-up committed: 91b072565 (2026-12-09)

- Codex P2 (comment 4853516229): `append`/`foreach` after `set n ::ns::` left a stale constant, so a computed `set $n` resolved and rename went ahead. Fixed in `analyser/handlers.rs` (`handle_var_binding_command` VarWrite arm and `define_vars_from_list` clear the constant).
- Red: `followup/red-2259-followup.log` (panic at rename_safety.rs:1345). Green: `followup/green-2259-followup.log`.
- Suites on 91b072565 (`followup/suites-91b072565.txt`): tcl-compiler 10530, tcl-lsp-core 3716, tcl-lsp-server 2483, tcl-cli 354, all 0 failed; `make rust-check` 0, `make prep-pr` 0.
- Reply posted (https://github.com/bitwisecook/tcl-lsp/pull/2887#discussion_r4855603891), thread resolved, PR body updated, `@codex review` requested on 91b072565.
- Corpus of 91b072565 against c15ee09e0 running (ci builds).
