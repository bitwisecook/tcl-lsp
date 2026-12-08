# #2254

Owner: group 5 agent (session_017u5g3Ljym8t9hiMyNJaeMa), claimed 2026-12-08.
Status: other chat.

## Log

- 2026-12-08: claimed. GitHub: open, no assignee, no open PR naming the issue. origin/rust d7c1f7b7.
- Prior work: b101c4d543 (parent 32d18edbdf) and 5effb7ceb8 (parent 218d022a7d) are on origin/work only, not
  ancestors of rust. 5effb7c also edits docs/LSP_RELEASE_PROVIDERS.md, which does not exist on rust: not reused.
  patches/2254/candidate.patch (base 559c1d2a, worktrees.tsv) applies cleanly to d7c1f7b7; hover.rs changed
  since base only in 96edb65c and 763040c8. candidate.patch already contains test-first.patch's three tests
  (applying both duplicates them), so only candidate.patch is used.
- Reachability (static, d7c1f7b7): every flagged helper is `#[cfg(test)]` — format_string_hover,
  sprintf_format_string_at_position, string_literal_with_percent_at, binary_format_context_at_position,
  word_token_at, binary_trailing_args, regsub_hover_text, regsub_subspec_at_position, string_literal_at,
  glob_pattern_at_position, regex_pattern_at_position, clock_format_string_at_position — so none exists in a
  product build. Their only callers are each other and the tests module. Product hover runs
  registry_pattern_format_hover → pattern_format_hover_for_command (registry pattern_args_words_for_dialect)
  → format_hover_for_command (registry format_string_args_words_for_dialect: Sprintf, Clock, Binary, Regsub).
- Draft beyond the candidate: drop the last module-level `#[cfg(test)]` wrapper `regsub_hover_text` (its two
  tests call regsub_hover_text_from_refs(&scan_regsub_backrefs(..)) directly); drop the history phrase
  "(unlike the former line splitter)" from literal_at_token's doc comment (pre-merge cleanup rule). After
  the change hover.rs has one `#[cfg(test)]` (mod tests) and no `allow(dead_code)`. The remaining
  tcl-lsp-core allow(dead_code) (semantic_tokens.rs ClockModifier protocol slot) is not a hover helper.
- Product hover, settled LSP (`tcl_probe.py lsp hover --require-fresh --server-bin …`; `--settle` is
  diagnostics-only and refused for hover). probe/run.sh, 10 cases:
  clock (braced), ::clock across a continuation line, format, ::format, scan, ::regexp,
  binary scan "cI", ::binary format {a4 i}, ::regsub \1, and a `puts "%Y %d"` control.
  before = /home/user/tcl-lsp/target/debug/tcl-lsp-server built from rust d7c1f7b7 plus the #2266 xtask/docs
  change (no product change), fresh; after = w2254 build with the helpers deleted, fresh. Both: 10× exit=0, 9 OK
  hovers plus NO_HOVER on the control; outputs identical once server/root lines are dropped (probe/before.txt,
  probe/after.txt). The registry path covers every family the dead helpers claimed, including the qualified
  spellings they could not see.
- Cargo: the archived candidate's three new tests did not compile on rust (E0308: `hover` takes `&AnalysisResult`;
  `Analyser::analyse` result passed by value). Fixed to `&analysis`. `cargo test -p tcl-lsp-core` → 40 binaries,
  3709 passed, 0 failed (registry_hover_handles_literal_format_arguments, registry_hover_labels_binary_arguments,
  registry_hover_uses_the_regsub_replacement_role ok).
- `make rust-check` first run exit=2: "registry-axes: docs/generated/registry-axes.md is stale". With the cfg(test)
  items gone, the scan reaches the rest of hover.rs. `cargo xtask registry-axes` regenerates the ledger; its diff
  only renumbers two already-waived sites (hover.rs:2338→2131 regsub `&`, 2621→2308 ARE anchors). Nothing new.
  Re-run: rust-check exit=0, prep-pr exit=0.
- Commit 8358870ae0, rebased onto rust f4335bdd2a (the 4 new commits touch none of the files;
  registry-axes --check OK after rebase). PR https://github.com/bitwisecook/tcl-lsp/pull/2786. Awaiting exact-head CI.
- Exact-head review/CI (8358870ae0): Codex review completed, no findings; no human reviews or review comments.
  Check runs: 32 success, 17 skipped, 0 failure. mergeable_state clean. Awaiting the owner's merge.
- Merged on the owner's instruction ("merge it"): PUT pulls/2786/merge (merge_method=merge, sha pinned to
  8358870ae0) → merged, merge commit 4f103c7dc2. `git merge-base --is-ancestor 8358870ae0 origin/rust` → true
  (rust 4f103c7dc2). Issue #2254: closed, completed, labels compiler,lsp,tech-debt.
