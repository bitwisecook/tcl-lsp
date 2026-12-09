# #2733 / C93 + C99 — group 14

Scope: the cases PR #2768 and PR #2770 left open — subcommand completion inside command substitutions in
ordinary Tcl procedure bodies, control-flow bodies (root and in-procedure), and Tcl/iRules array indices.
Draft review: draft-review.md (archived C93/C99 drafts reviewed against 79857da2; adapted, none applied verbatim).

## Change (branch claude/group14-2733; local commit 7029bb42 on rust 5ed35363, rebased from a44291bb)

- Capture opens in global, single-segment, written-brace `proc` bodies (whole-file walk: scope rooted at the
  written `proc` head; per-item walk: isolated pass captures body-relative rows, graft shifts them and roots
  owner chains at the definer head). tcl-lsp-db memoises the capturing pass under `CompletionBodyKey`
  (wraps `ItemBodyKey`; interned-GC lists and docs updated). No request-time reparse.
- Control-flow bodies at the root and inside those procedures, including the `Foreach` hook (registry Body
  role + clause plan + CONTROL_FLOW trait; no command names).
- Array indices: lexer `scan_array_index_observed` reports complete `[...]` spans; only while capture is on
  they go through `collect_cmd_subst_reads` with reads discarded. Escaped `\[` and braced data stay inert;
  an iRules runtime eval in an index revokes capture for the run.
- `!original_event_bodies.is_empty()` proxy replaced by an explicit `event_capture_revoked` flag.
- KCS kcs-feature-completions.md: new "Inside a command substitution" section (kcs-example.tcl, kcs-oracle.txt:
  tclsh 8.6.18/9.0.5 evaluate the index substitution and the proc/foreach bodies; braced text is not run).

## Red first (base a44291bb + tests only) — c93-red.log

lexer 2 FAILED, compiler 1 FAILED, db 1 FAILED, server lib 2 FAILED, e2e 6 FAILED / 102 passed.
Fresh LSP red (red-probe.txt, 0-based positions; probe/*.tcl): proc_direct 0:28, root_if 0:25, root_while 0:28,
proc_if 1:29, idx_tcl 0:19, idx_quoted 0:20, idx_nested 0:27 → 0 items; root_foreach 0:30 → 99 global
names; idx_irule 1:21 → 19 global names.

## Green — c93-green.log, green-probe.txt

All named tests pass (lexer 2/2, compiler 5/5, db 3/3, server lib 2/2, e2e completion 109/0).
Fresh LSP (server mtime after last source change): the seven `string le` cases → `length`; root_foreach and
idx_irule → `scan`, `seconds`; neg_idx_escaped and neg_idx_braced → 0 items.
Subagent full suites: lexer, compiler (6998 passed), db (lib 114, memory_growth, interned_gc), server (lib 661,
e2e 1786 passed). Full gates are rerunning on the rebased head.

## Open / risks

Not captured: namespaced/nested/OO/OptProc bodies; switch/catch/apply/uplevel/namespace eval bodies;
substitutions inside an `expr` index. Rebinding the owner from another file untested. Memory: memory_growth
plateau passes with little headroom; one `CompletionBodyKey` per eligible global proc body per revision.

## Gates and PR (2026-12-09)

Final head a42485b5 (rebased onto rust 5ed35363; ledger regenerated with `cargo xtask registry-axes`):
`cargo test -p tcl-lexer`, `-p tcl-compiler`, `-p tcl-lsp-db`, `-p tcl-lsp-server` exit 0 (server e2e 1786
passed), `make rust-check` exit 0, `make prep-pr` exit 0 (first prep-pr run hit ENOSPC while building
tcl-lsp-core; rerun after freeing stale build outputs). gates.summary has the timings.
PR #2849: https://github.com/bitwisecook/tcl-lsp/pull/2849 — `Refs #2733`, not Closes: namespaced/nested/OO
procedure bodies, switch/catch/apply/uplevel/namespace eval bodies and `expr`-index substitutions remain.

## 2026-12-09 11:35Z — merge-train review (10:15Z): MERGE AFTER FIX, needs #2859 first

Both fixes (one array-index scanner `scan_array_index_observed(.., var_syntax, observe)`; `scope.rs` finding the
index `(` with `bare_var_name_end(.., config.var_syntax)`) need #2859's `bare_var_name_end` and
`VarSyntax::Tcl84`, which are not on rust (checked at 51f75ee9). Plan: once #2859 merges, merge rust into
claude/group14-2733 (no rebase), apply both, and add `completion_item_body_analysis` to tail_profile.rs (nit).
