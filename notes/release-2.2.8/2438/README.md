# #2438 and C215 string repeat containers

The [exact issue](report.tcl) prints one empty line on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The [index range control](repeat-range.tcl) prints `{} a`. Its first index is outside the returned string and its second index selects the last character. The earlier literal, assigned, nested and shadowed cases preserve the controls for W230 and W232. [60 Tcl reference runs](tcl-results.json)

- The [leading-zero count](radix-control.tcl) gives eight copies on Tcl 8.4–8.6 and ten on Tcl 9.0–9.1. The index at eight returns the empty string on the former releases and `a` on the latter.
- The [invalid octal count](invalid-count-control.tcl) raises on Tcl 8.4–8.6. Tcl 9.0–9.1 reads it as a decimal count of nine and returns the empty string at index nine.
- The [hexadecimal count](repeat-prefix.tcl) gives three copies on all five releases. The [zero and negative counts](repeat-zero.tcl) give empty strings.
- The [shadowed repeat](repeat-shadow.tcl) selects `a` at index nine. Its `string` command resolves to a local procedure that returns ten copies.
- The [byte-array repeat](repeat-bytes.tcl) preserves `c3a9c3a9` on every Tcl release. The route leaves byte-array inputs to Tcl, which has release-specific representation rules.

Run each fixture by file name from this directory to preserve the trace shown on Tcl errors. From the issue worktree, compare the fresh diagnostics and the optimiser output using the exact pinned interpreters.

```sh
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$path" --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$path" --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"$CARGO_TARGET_DIR/debug/tcl" opt --profile full --dialect "tcl$release" "$path"
```

## Fresh product baseline

A clean build of rust `d3f6e2d34` supplied both binaries. In all 55 comparisons, CLI and settled LSP agree after converting coordinates. The two original list-index calls keep W230 on every profile. Both surfaces miss W232 on the original repeat call on all five profiles. The literal and variable controls retain their warnings, and the in-range and shadowed controls stay quiet. [Fresh diagnostic positions](fresh-diagnostics.tsv)

The optimiser ran under each of the five profiles and every output ran on the five pinned Tcl interpreters. The matrix compares stdout, stderr, exit status and Tcl completion and result. Thirty of 275 runs differ. On Tcl 8.4–8.6 the leading-zero witness prints `8 {}` before optimisation and `10 a` afterwards. The invalid octal count changes from exit 1 to exit 0. Both failures reproduce when the optimiser profile and the interpreter release match. C224 records those rewrites. [Original and transformed results](fresh-rewrites.tsv)

The compiler regression now expects W232 at the reported index and retains the earlier controls. The CLI regression expects disputed repeat counts to execute at runtime and keeps the fold for `string repeat a 3`. Both regressions failed against unchanged production code. The compiler returned no W232 where the test expected the final `9`. The optimiser returned `puts {10 a}` where the test expected the program to retain the leading-zero count. The [working patch](candidate.patch) lets diagnostics and source rewrites read a single bounded registry route. Both focused regressions then passed with the shared route.

## First candidate CLI replay

The CLI built by the passing integration test reports W232 at 3:34 on all five profiles. The original W230 positions remain 1:21 and 2:27. The in-range and shadowed controls stay quiet. Every one of the 275 original-versus-rewritten comparisons matches Tcl for stdout, stderr, exit status, completion and result. CLI SHA-256 `b0374df6752bd37570653d341ddd6020f65928366087eaa0671fd2a21e27d885`. The working patch now passes the already-resolved count to the shared repeat core without converting it back to a word. Both products need a fresh replay with that refactor. [CLI diagnostic positions](preliminary-cli.tsv)

## Fresh candidate replay

The rebuilt CLI and settled LSP agree in all 60 diagnostic comparisons. The original W230 positions are CLI 1:21 and 2:27, and LSP 0:20 and 1:26. W232 now lands at CLI 3:34 and LSP 2:33 on all five profiles. The assigned, nested, range and count controls agree across both surfaces. [Diagnostic positions](candidate-diagnostics.tsv) [Binary hashes](candidate-binaries.sha256)

All 300 rewrite comparisons preserve stdout, stderr, exit status, completion and result. That includes 25 runs of the byte-array control. The matching result columns show the common outcome of original and transformed source. `cargo xtask value-transfers` also passed and regenerated the `string repeat` inventory row. The crate suites and repository gates are pending. [Rewrite results](candidate-rewrites.tsv)

## Legacy callback control

The combined crate run passed the original CLI and compiler regressions, then the registry suite rejected a negative repeat count result from the legacy fold callback. The existing test expects the callback to decline a negative count. Tcl returns the empty string, which the shared direct evaluator supplies to diagnostics and source rewrites. The candidate keeps the callback's sign check at its entry point. The focused registry control passed after rebuilding the affected dependencies. The five touched crate suites passed 13,371 tests, including both issue regressions, with seven existing ignores. Both repository gates and the revised product comparisons are pending.

```sh
cargo test --locked -p tcl-cmd-core -p tcl-registry -p tcl-compiler -p tcl-cli -p tcl-spectcl
make rust-check
make prep-pr NPROC=4
```

## Revised candidate and PR

PR #2932 at `bc5e48499` preserves the signed-count guard at the legacy entry point. The revised, freshly built CLI and settled LSP match all 60 earlier diagnostic comparisons. W232 points to CLI 3:34 and LSP 2:33 on every pinned profile. All 300 original-versus-rewritten comparisons preserve stdout, stderr, Tcl completion and result, and exit status. Both local gates passed, including all 30 smoke tests. [Diagnostic comparisons](revised-diagnostics.json) [Rewrite comparisons](revised-rewrites.json) [Build hashes](revised-binaries.sha256) [Tested patch](revised-patch.patch) [PR #2932](https://github.com/bitwisecook/tcl-lsp/pull/2932) [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49185879847)

PR #2932 merged into `rust` as `c66259ff8` after clean review, successful Performance and 31 successful CI jobs. The merged tree is identical to the tested PR tree. [Merge](https://github.com/bitwisecook/tcl-lsp/commit/c66259ff83c20e061ed03fa7797dcee951aebfdd) [Performance](https://github.com/bitwisecook/tcl-lsp/actions/runs/49185879780)

## Merged rust verification

Fresh `2.2.8-rc.1+gc66259ff` CLI and settled LSP passed all 60 diagnostic comparisons on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Both reported W230 ranges remain at CLI 1:21 and 2:27 and settled LSP 0:20 and 1:26. W232 now points to CLI 3:34 and settled LSP 2:33. The range and shadow controls retain their expected positions. All 300 original-versus-rewritten comparisons passed for stdout, stderr, Tcl completion and result, and exit status. Both CLI and compiler regressions are in `rust` `c66259ff8`. GitHub closed #2438 as completed after the verification comment. [Verification comment](https://github.com/bitwisecook/tcl-lsp/issues/2438#issuecomment-7684261237) [Diagnostic comparisons](merged-diagnostics.json) [Rewrite comparisons](merged-rewrites.json) [Build hashes](merged-binaries.sha256)
