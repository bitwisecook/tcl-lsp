# #2733 / C93 — archived draft review (group 14)

Owner: group 14 agent. Read-only review of `notes/C93/follow-up/*`, `notes/C93/c99/*` and the top-level C93/C98
drafts against rust 79857da2. Applicability was checked with `git apply --check` in a throwaway worktree on
79857da2 and against temporary indexes on 234fe399f, 8799c2e32, 97149b95d, 210dfb2a6 and 755641f7. Nothing was built.

| Draft | Inferred base | Applies to 79857da2 | Scope | Test status | Decision |
|---|---|---|---|---|---|
| follow-up/grouped-head-*, outer-bracket-control-* | 8799c2e32 + #2770 candidate | already in tree via #2770 (tests at completion.rs:907/922) | grouped head; control body via bracket | red 94/2 → green 96 | drop |
| follow-up/c93-proc-implementation | #2770 candidate (97149b95d…755641f7) | no: handlers.rs:2408, per_item.rs:1511 fail (#2426 routes non-method bodies through `analyse_irules_proc_body`) | global proc bodies via `DeferredBody.completion_owner` + `ItemBodyKey` bit; rebases rows in `graft_proc_body`; drops `scope_path.is_empty()`; swaps the iRules gate | never run | adapt |
| follow-up/c93-root-control-implementation | stacks on proc-implementation | only after it (verified on 210dfb2a6) | seeds `event_control_owner = completion_root_head` at root | never run | reuse with proc |
| follow-up/c93-root-control-only-implementation | 210dfb2a6 | yes | root only + gate swap; overlaps proc-impl | never run | drop |
| follow-up/c93-root-control-test-first, root-control-product-memo-test | 210dfb2a6 | yes | e2e positive + rebound `if`; backend 1 cold / 0 warm analyses, inert braced data | never run | reuse |
| follow-up/c93-root-edit-invalidation | 210dfb2a6 | yes alone; same anchor as memo test (lib.rs:38978) | same-URI opaque edit invalidation | never run | adapt (merge with memo test) |
| follow-up/c93-proc-test-first | pre-merge | no | — | — | drop |
| follow-up/c93-proc-test-first-rebased | 97149b95d+ | yes | e2e proc + `if` positive and rebound; db memo / offset shift | never run | reuse (+ direct `proc p {} {set c [string le]}`, `rename proc` guard) |
| c99/test-first | ~210dfb2a6 | yes | Tcl direct/quoted/nested indices; iRules index; escaped-bracket and braced negatives | unrun (direct positives probed red) | reuse |
| c99/scanner-test-first + scanner-implementation | lexer, current | yes, in sequence | `scan_array_index_observed` | unrun | reuse |
| top-level c93-*, c93-e2e, completion-addendum, c98/* | 234fe399f / candidate | no, or already in tree | pre-#2770 drafts | — | drop |

## Why each shape has no subcommand completion on 79857da2

The server uses the indexed path only when a captured row covers the cursor (tcl-lsp-server/src/lib.rs:26678-26720);
otherwise `completions` takes the line's first word as the command (completion.rs:1320-1345): 0 items for Tcl,
the 19 globals for iRules.

1. Proc body: the per-item path defers the body (handlers.rs:2390); `analyse_proc_body_isolated`
   (per_item.rs:1417/1433) never opts into capture; `ItemBodyKey` (tcl-lsp-db lib.rs:3986) has no capture bit;
   `graft_proc_body`/`rebase_fragment` never shift `event_substitution_commands`; `Hook::Proc` returns early
   (commands.rs:1821); control bodies in procs are blocked by `scope_path.is_empty()` (commands.rs:2931-2934).
2. Root control body: `walk_commands_top_level` never seeds `event_control_owner` (state.rs:2563-2570); the
   `unchanged` gate (commands.rs:586) and filter (687) require `!original_event_bodies.is_empty()`, filled only
   for iRules (state.rs:2477, per_item.rs:554, commands.rs:3151).
3. Array index: `$a([string le])` is one `Var` token (lexer.rs:1063 → ranges.rs:113); capture descends only into
   `TokenType::Cmd` (scope.rs:904, 2520).

## Plan

- Gate: replace the `!original_event_bodies.is_empty()` proxy with an explicit capture-revoked flag set in
  `clear_event_substitution_commands` (commands.rs:3140). Not the archived `!irules_runtime_eval_seen` swap: it
  loses the unfinished-event resets (3199/3217).
- Root + proc: proc-implementation + root-control-implementation, adapting the two rejected hunks so the
  `event_control_body` scope opens around both `analyse_irules_proc_body` and `analyse_body`
  (handlers.rs:2410-2414, per_item.rs:1514-1518). Global, single-segment, written-brace procs only.
- Array index: c99 scanner patches; in the two `Var` loops, while a capture is active, scan the index and forward
  closed, valid spans to `collect_cmd_subst_reads` (synthetic `Cmd` end = last inner byte, #527), discarding
  variable reads.
- Tests first: root-control-test-first, proc-test-first-rebased (+ direct proc, `rename proc`), c99/test-first,
  memo test merged with root-edit-invalidation.

## Risks to test

Invalidation (unchanged body, later `rename proc {}`), rebound owners (owner-chain trust check,
completion.rs:2006-2020), inert braced data, iRules eval inside an index (`$a([eval {rename clock {}}])`, possibly
a pre-existing C91-class gap). Performance: more retained rows per root command and proc fragment (P59/P55) —
recorded separately, benchmark-recipe.md not yet run.
