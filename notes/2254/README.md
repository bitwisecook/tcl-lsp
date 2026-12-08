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
