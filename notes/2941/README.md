# #2941 Tcl array element keys

S14 moves the array-key classifier to `tcl-syntax::naming`. A source read can use a qualified or punctuated array name while an existence proof still needs the stricter local-bareword form. The owning regression failed with an unresolved `ElementKey` import before the move.

## Baseline on rust

The fresh `c66259ff8` binaries agreed on 85 CLI and settled LSP comparisons for the 14 [#2822 fixtures](../2822/repros) and [three added controls](repros), and 425 original-to-optimised Tcl comparisons. The exact `incr a($k)` report prints `2` and emits neither W210 nor W211.

The [C47 existence query](repros/c47-exact.tcl) retains I230 at CLI 1:17 and LSP 0:16, with no W210. Its [called control](repros/c47-called.tcl) prints `done`. The [C48 computed getter](repros/c48-computed-get.tcl) has no W211 and prints `5`. These are the baseline results on all five release profiles and pinned shells.

The [C50 index control](repros/c50-namespace-index.tcl) prints `1 2 3 2 0` in each pinned Tcl. `tcl explore --show interproc --json` reports `::local` as impure with `writesGlobal: true` because it includes `::seen` from its key when checking for qualification. The plain-index control stays pure and the root-qualified array write is correctly global. CLI and settled LSP report no W210 or W211 on the fixture.

```sh
cargo build --locked -p tcl-cli -p tcl-lsp-server
bin="$CARGO_TARGET_DIR/debug"
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$repro" --tcl-bin "$bin/tcl" --dialect "tcl$release" \
  --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"$bin/tcl" explore "$repro" --show interproc --json
"$bin/tcl" opt --profile full --dialect "tcl$release" "$repro"
```

Use `8.4`, `8.5`, `8.6`, `9.0` and `9.1` for `release`. Run each rewrite against the original on all five shells, from the same temporary filename. Capture direct stdout, stderr and exit status, and source both files under `catch` to capture completion code and result.

## Candidate validation

`explore_uses_the_array_base_to_classify_namespace_effects` fails against the baseline CLI. It expected `::local` to be pure, and the summary reported `pure: false` and `writesGlobal: true`. The candidate uses the resolved array base for qualification and for checking `global` aliases. It also uses the array base when identifying the namespace of a variable side effect. The original `::outer` and `::plain` summaries pass, and the [alias control](repros/c50-aliased-index.tcl) stays a global write and prints `4 4` under all five reference releases.

The fresh candidate CLI and language server agreed on all 115 fixture/profile comparisons and matched the baseline diagnostics. Every original and rewritten program agreed in 575 comparisons across Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Both existing computed-key update regressions passed. [Candidate matrix](candidate-validation.tsv)

## Qualified alias control

The [qualified alias control](repros/c50-qualified-links.tcl) adds rooted `global` and `variable` links and a computed alias target. Each of the five pinned shells prints two lines of `5 6 7 8` and a line of `ok ok` for the qualified and quoted controls. The writes through the local names reach the outer arrays and the declaration-only procedures return normally. The extended Explorer regression failed on the first candidate at `::global_link`, where `writesGlobal` was `false`. That candidate had started to ignore the namespace separators inside the index, so the summary could no longer rely on that accidental qualification for writes through an alias.

The revised implementation shares the registry's local alias tail rule and uses existing invocation-word facts to retain unknown targets for dynamic aliases. Both static aliases and the computed alias report caller-visible writes in the revised candidate. The `tcl-syntax`, `tcl-registry`, `tcl-compiler` and `tcl-cli` suites passed with 13,270 tests. The six existing manual tests remained outside the normal tier. The ownership and formatting checks passed for that candidate. A later quoted and escaped control reproduced a mismatch before the smoke gate completed.

## Quoted and escaped declarations

The declaration-only procedures using quoted `global` text and escaped `variable` text both report `writesGlobal: false` on `c66259ff8`. The preceding candidate gave `writesGlobal: true` for both. The follow-up reuses the existing effective invocation-word reader so it can distinguish these static Tcl values from actual substitutions. The revised CLI and settled LSP repeated all 115 diagnostic comparisons and 575 Tcl execution comparisons successfully, including the added controls. The touched compiler and CLI suites and both pre-push gates are running again.

These controls now also exercise an empty alias name and literal and computed argument expansion. The pinned Tcl shells print `ok 9 9` for the empty-name control, and Tcl 8.5–9.1 print `ok 10 10 ok` for the expansion controls. The baseline summary reports no write for an empty-name or literal-expansion declaration. The candidate keeps the distinction between an empty local name and an unresolved target, and retains the existing source-argument convention for expansion.

The final alias candidate is `d3b0fbb34`. `cargo test --locked -p tcl-compiler -p tcl-cli` passed 11,171 tests with six pre-existing ignored tests. The final fresh CLI and settled LSP comparison covered 115 fixture/profile pairs, and all 575 original/transformed runs agreed in stdout, stderr, completion result and exit status. Both pre-push gates are in progress.

Both local gates passed for d3b0fbb34, and [PR #3020](https://github.com/bitwisecook/tcl-lsp/pull/3020) is open into rust. CI and review are pending. The issue remains open until the fresh merged-build replay.

The [review of d3b0fbb34](https://github.com/bitwisecook/tcl-lsp/pull/3020#issuecomment-7696265565) completed with no findings. CI is still running on that commit.

PR #3020 merged into rust at be00f1758 after 32 successful CI checks, two configured skips and a clean review of d3b0fbb34. The merge has both expected parents. The fresh merged-build replay is running.

The first merged-build run returned matching results for all 115 CLI/LSP pairs and 575 Tcl rewrite comparisons. An additional direct explorer check reported the C50 local array write as global on every profile. That build reused workspace artifacts after the shared target was used by another issue, so its revision stamp does not establish the compiler provenance. The issue is still open. The shared target was cleaned before restarting the product build, and the direct explorer scope checks now run before the full replay.

## Verified on the merge

A clean build of be00f1758 reported tcl 2.2.8-rc.1+gbe00f175. The cache was cleared before this build. All 72 applicable scope and alias controls passed via the explorer on Tcl 8.4–9.1. The 115 CLI and settled LSP comparisons and 575 original/transformed Tcl comparisons matched the recorded controls byte for byte. The three focused Rust regressions passed on the merge.

- CLI SHA-256 cf0f6a9d2f963b8f90a09966b05c0ce2bab7e22eccea451e6365ef4c0566dc33
- Language server SHA-256 5db7021376bcc366e2ab87a4c29162d841c66bfb4da4c72cf27f627a4b555149

#2941 closed as completed on [the verification comment](https://github.com/bitwisecook/tcl-lsp/issues/2941#issuecomment-7697555781).
