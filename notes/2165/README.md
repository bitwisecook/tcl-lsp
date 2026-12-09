# #2165 — a prefix operator before an iRules word comparison

Owner: group 15 agent (session claude/determined-dijkstra-altm52).

## Appliance evidence (already answered; not re-asked)

`evidence/bigip/questions/expr-prefix-operator-grouping.md` on `bigip-21-question-answers` (00585c449b), status
**answered on 21.1** (BIG-IP 21.1.0.1 build 0.0.26, 2026-11-28, TMM `RULE_INIT`, all four TMMs agree), transcript
`evidence/tcl/bigip-bq-expr-prefix-before-word-comparison.md`:

```text
BNC12|1 can't use non-numeric string as operand of "!" | 0 1      <- ! "abc" contains "z" | not 1 starts_with ""
BNC12b|0 1 | 1 can't use non-numeric string as operand of "!"     <- ! ("abc" contains "z") | (! "abc") contains "z"
```

So `!` and `not` bind tighter: `(! A) contains B`. The compiler's `UNARY_BP` (24, `rust/tcl-syntax/src/expr/parser.rs`)
already groups that way; `rust/tcl-irule-test/tcl/expr_ops.tcl` does not.

## The product disagreement (rust 0f9271d8)

`expr_ops.tcl::_rewrite_tokens` emits `!` and then rewrites the comparison, so `! $x contains y` becomes
`! [::tmm::expr_ops::_contains $x y]` — the loose reading. `not $x starts_with y` is refused by
`_refuse_unmeasured_prefix_grouping` ("unmeasured TMM operator grouping"), which the evidence now makes stale. The
harness runs in-process on tcl-vm through `LiveSession` (`rust/tcl-irule-test/src/live.rs`), which `f5-cli`'s
`simulate_irule` also uses.

## Residual not covered by the evidence

`~`, unary `-` and unary `+` before a word comparison are unmeasured. They stay as they are in the harness (loose) and
are asked in `evidence/bigip/questions/expr-other-prefix-operators-before-word-comparison.md` (pushed to
`bigip-21-question-answers` as 176b71107c). The compiler groups them tight like `!`.

## Fix (branch claude/group15-2165 from rust 0f9271d8)

The harness groups a run of `!`/`not` with the operand after it when a custom comparison follows:
`! "abc" contains "z"` → `[::tmm::expr_ops::_contains [::expr {! "abc"}] "z"]`. The refusal is removed. The live-VM
test `prefix_negation_binds_tighter_than_a_custom_comparison` (inside
`tmm_word_boolean_operators_are_rewritten_to_their_tcl_equivalents`) replaces `unmeasured_unary_grouping_is_refused`.
Measurements §4a gains *Prefix operators before a word comparison*.

## Red / green (LiveSession on tcl-vm, `source scripts/dev/agent-build-env.sh`, worktree target)

```
cargo test -p tcl-irule-test --lib tmm_word_boolean_operators_are_rewritten_to_their_tcl_equivalents
```

- Red, harness fix stashed (test as committed): panicked at `live.rs:363:60`,
  `Eval("unmeasured TMM operator grouping in expression {not 1 starts_with \"\"}: …")`;
  `test result: FAILED. 0 passed; 1 failed; … 32 filtered out`.
- Red, same with the `!` assertion run first: panicked at `live.rs:363:9`, `left: "0"` `right: "1"` —
  `expr {! 1 starts_with ""}` gives 0 (loose) where TMM gives 1.
- Green, fix applied: `test result: ok. 1 passed; 0 failed; … 32 filtered out`. The test also checks
  `! "abc" contains "z"` and `(! "abc") contains "z"` raise `can't use non-numeric string as operand of "!"`, and that a
  loaded rule with `if { not 1 starts_with "" }` selects its pool.

## Compiler side (already agrees)

`target/debug/tcl opt --profile full --dialect f5-irules prefix.irul` (wt-2151 build of rust 0f9271d8 + #2151, which
touches no expr code) folds `expr {! 1 starts_with ""}` and `expr {not 1 starts_with ""}` to `1` (O101) and
`! ("abc" contains "z")` to `1` — the TMM answers. No compiler change.

## Gates (worktree fast-forwarded to rust b91eb08575, `scripts/dev/agent-build-env.sh`)

- `cargo fmt --all` exit 0, no diff.
- `cargo test -p tcl-irule-test` exit 0: 10 result lines, 56 passed, 0 failed.
- `make rust-check` exit 0 (`dialect-drift: OK`; `ok: every xtask gate is reachable from xtask-check`).
- `make prep-pr` first run exit 2 in `typecheck-ts`: `Cannot find name 'zlib'`, `vscode-languageclient/browser` has no
  `BrowserMessageReader`. Cause: the worktree's `editors/vscode/node_modules` was half-installed (34 of 66 `@types/node`
  files, 10643 of 12063 files; no `vscode-languageclient/browser.d.ts`). `make typecheck-ts` alone repeated it. Fixed by
  `rm -rf node_modules && npm ci` (12063 files, matches the main worktree); `make prep-pr` re-run.
- `make prep-pr` re-run after `npm ci`: exit 0, tree unchanged (only the three changed files).

## PR https://github.com/bitwisecook/tcl-lsp/pull/2848 (commit 5aa04f3fbd on rust b91eb08575)

One product commit: `rust/tcl-irule-test/tcl/expr_ops.tcl`, `rust/tcl-irule-test/src/live.rs`,
`docs/design/f5/bigip-irule-parser-measurements.md` §4a. `cargo test -p f5-cli` (same `LiveSession`): 196 passed / 0
failed on the earlier base 0f9271d8 + the same change.

Exact-head review: Codex summary comment 7537038008 on 5aa04f3 — "Completed", `has_any_findings: false` (2026-12-09T01:27Z).

## Base merge 2607a3dafd (rust c15ee09e0a, includes #2821 serde fix)

`git merge origin/rust` (no conflicts), `cargo fmt --all --check` clean, `cargo check -p tcl-irule-test --all-targets` exit 0; pushed so the required cargo-deny re-runs.

User instruction (2026-12-09 ~10:04Z): when all group 15 PRs are ready, pause; do not merge and do not enable auto-merge. auto_merge is null on #2816, #2826, #2840, #2848.

CI blocked 2026-12-09T12:56Z: #2848 run 48225510255 had every queued job cancelled with no runner at 10:18Z (and 10:43Z on #2848) — not a test failure; the jobs that ran passed. One re-run of failed jobs (attempt 2, 12:04/12:14Z) was cancelled the same way at 12:48Z. One re-run used; awaiting user (re-run, or say to re-run again). No merge, auto_merge null.

User instruction (2026-12-09 ~13:16Z): do not run any CI (no re-runs, no CI-triggering pushes); the coordinator handles CI. Still no merging and no auto-merge.
Clarified (~13:45Z): pushing is allowed, but cancel the CI run a push starts; never start CI.
