# C13 / #2288 — group 1 evidence

Product branch: `claude/sleepy-carson-szmspg` from `origin/rust` d7c1f7b7.

## Oracles

C Tcl (manifest-pinned 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0): [eval-plus.tcl](eval-plus.tcl) →
[eval-plus.oracle.txt](eval-plus.oracle.txt). `eval +[build]` substitutes the built script again on every release
(`can't read "secret": no such variable`); the `eval [build]` control returns 1.

```
for v in 8.4 8.5 8.6 9.0 9.1; do ~/.local/bin/tclsh$v eval-plus.tcl; done
```

Tk 8.6.18 and 9.0.5 built from `tmp/tk*/unix` against the pinned Tcl trees, run under `xvfb-run`:
[tk-bind-plus.tcl](tk-bind-plus.tcl) → [tk-bind-plus.oracle.txt](tk-bind-plus.oracle.txt).

```
xvfb-run -a env LD_LIBRARY_PATH=$d/tcl$v/unix:$d/tk$v/unix TCL_LIBRARY=$d/tcl$v/library \
    TK_LIBRARY=$d/tk$v/library $d/tk$v/unix/wish tk-bind-plus.tcl
```

- `bind`, `canvas bind` and `text tag bind` append a `+script` (both handlers run for `bind`).
- `ttk::treeview tag bind` stores `+two` literally and replaces: it must **not** declare the append syntax.
- `eval +[build]` inside wish: `invalid command name "+lappend"`.

## Before the fix (fresh binaries, d7c1f7b7)

`python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed …` → [cli-before.txt](cli-before.txt):
W101 only, no W105 for `eval +[build]` in tcl8.6 and tcl9.0; the historical bind source is clean.

`tcl_probe.py cases notes/2288/c13-cases.toml --require-fresh` → [cases-before.txt](cases-before.txt):
17 passed, 6 failed — the six failures are exactly `eval +[build]` missing W105 (CLI on 8.4–9.1, settled LSP).
Controls pass: `eval [build]` clean, quoted `"+[build] $x"` and composite `+$x[build]` draw W105, Tk bind `+[list …]`
clean, interpolated bind script draws W105.

Regression tests written first and watched fail:

```
cargo test -p tcl-compiler --lib plus_prefix_is_ordinary   # FAILED (no W105)
cargo test -p tcl-lsp-server --test e2e -- eval_plus_command_body tk_additive_bindings
#   eval_plus_command_body_fires_w105 FAILED, tk_additive_bindings_stay_silent ok
```

## Fix shape

- `tcl-registry`: `CommandSpec::plus_append_args` / `SubCommand::plus_append_args` (`&[u8]`), queried by
  `CommandRegistry::plus_appends_script` and `DocumentCommandSurface::plus_appends_script` (a document stub
  declares no such position). Declared on `bind` `[2]`, `canvas bind` `[2]`, `text tag` `[3]`; treeview left
  undeclared with the oracle cited. Sweep: every declared index must be a Body position.
- Analyser W105: the leading-`+` exemption now also requires the registry fact; consulted only after the body
  word starts with `+` and decomposes to one command substitution, so ordinary bodies pay no lookup or allocation.
- SpecTcl: `arg N -plus-appends` (vocabulary 2.3) at command and subcommand scope; studio coverage witness, schema
  (`IndexList`), draft, renderer (`arg_row_statements`) with a round-trip test, help/relations/example, DSL hover and
  the `arg` option table; regenerated `docs/references/command-spec/fields.md`; README vocabulary changelog, per-arg
  flag table and both coverage matrices; `command-registry.md` field row. No GAPS entry needed. Pack goldens
  re-recorded: only `spec` digests change (checked by masking the digest and diffing the rest).
- W105 KCS page documents the narrowed exemption.

## Rewrite check (W105 brace-wrap quick-fix)

C13 newly offers the W105 fix on `eval +[build]`. Applied through the LSP
(`tcl_probe.py lsp code-action fix-orig.tcl --at '+[build]' --select --apply 'Wrap code block'`):

- Before the span fix it produced `eval {+[build]}]` — every pinned release fails to parse it
  ([fix-compare-before-span-fix.txt](fix-compare-before-span-fix.txt)). Composite shapes that already drew W105
  (`+$x[…]`, `a[…]`, `$x[…]`) had the same defect and also braced the normalised `${x}`: finding C138.
- After: `eval {+[build]}` ([fix-applied.tcl](fix-applied.tcl)). [fix-compare.txt](fix-compare.txt) — original and
  fixed both exit 1 with no stdout on 8.4.20–9.1.0; the original fails reading `$secret` (second substitution), the
  fixed one evaluates the braced script once (`invalid command name "+puts $secret"`). The difference is the intended
  removal of a substitution round, which is why the fix is classed `BehaviourHardening`, not semantics-equivalent.
- Unit test `w105_fix_wraps_the_whole_written_word_2288` pins the five shapes, quoted word included.

## After the fix

`tcl_probe.py cases notes/2288/c13-cases.toml --require-fresh` → [cases-after.txt](cases-after.txt): 23 of 23 pass.
CLI: [cli-after.txt](cli-after.txt) — `eval +[build]` now W101 + W105 (error) in tcl8.6 and tcl9.0; the historical bind
source stays clean.

Side observations (separate findings, not fixed here): C139 (tcl-spectcl cache test fails in the full lib run on
clean rust), C140 (W105 absent inside a command substitution).

PR: https://github.com/bitwisecook/tcl-lsp/pull/2794 (commit 5764c609). Crate suite counts: [suites.txt](suites.txt).

Performance: no P entry. The registry lookup and its `Vec<&str>` run only for a `+`-prefixed body that decomposes to
one command substitution; every other body takes the same path as before.

## Review follow-up (b2525766)

Codex review on 5764c609 (both P1, both valid against AGENTS.md):

1. The W105 edit span was re-derived in the analyser. It now reads `segmenter::written_word_span` (the word's
   fragments, last one widened through `tcl_lexer::word_span_at`), threaded by reference from the segmented command
   through `process_command` / `WordFacts` to the body dispatch. Widening the segmenter's representative compound
   span itself was tried and reverted: `differential_group`, `differential_segment` and `differential_word_expr`
   (five tests) pin the current convention across three owners.
2. A new `#[allow(clippy::too_many_lines)]` in `registry_sweep.rs`: removed; the check helpers moved to module scope.

Re-validated on b2525766: tcl-compiler, tcl-lsp-server and tcl-registry suites pass; `make prep-pr` and
`make rust-check` pass; probe cases 23/23; the LSP-applied fix is still `eval {+[build]}` (fix-compare.txt holds).
CI on 5764c609: 33 success, 16 skipped. Threads answered and resolved.

## CI at head b2525766 (2026-12-08)

`gh api repos/bitwisecook/tcl-lsp/commits/b2525766/check-runs` → `{"skipped":16,"success":33}`, no failures.
PR #2794: `mergeable: true`, `mergeable_state: "clean"`. Both review threads from the 5764c609 Codex review answered and resolved; no new findings on b2525766.
Awaiting merge; ancestry and #2288 closure not yet verified.

## Merge (2026-12-08)

`gh api -X PUT repos/bitwisecook/tcl-lsp/pulls/2794/merge -f merge_method=squash` → merged, sha e12a99bab48dd7c0b72e530031af0b486f2141b1 (one product commit, 57 files).
`git merge-base --is-ancestor e12a99ba origin/rust` → ok. #2288: closed, state_reason completed, 2026-12-08T22:45:53Z.
#2288, C13, C138 → verified complete. C139 (spectcl cache test, pre-existing) and C140 (no W105 inside command substitution) stay reproduced.
