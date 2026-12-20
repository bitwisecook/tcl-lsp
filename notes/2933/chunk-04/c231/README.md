# C231 increment result forwarding

Fresh `tcl` and `tcl-lsp-server` were built in an isolated worktree on merged `rust` at `294af8a9d` with `cargo build --locked -p tcl-cli -p tcl-lsp-server`. The Tcl binaries from `make ensure-tcl-deps` reported 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

The fail-first CLI test at `380ed8eb6` failed with pinned Tcl 8.4.20. The original held-C-int program prints `-2147483648`, and O100 forwards `2147483648`. `replay.py` compares the original and the `tcl opt --profile full` output both by file execution and through `source`, recording stdout, stderr, status and the sourced result. For the matching-profile and generic-dialect cells the baseline matched 64/70, with 176/210 across all dialect and interpreter pairs. The six target discrepancies are the held-C-int write with selected 8.4 and generic profiles, and both implicit and explicit local immediates with selected Tcl 9.0 and 9.1 profiles. O103 folds those Tcl 9 procedure calls from `-9223372036854775808` to `9223372036854775808`. The in-range procedure still folds to `41`.

The registry cell update is shared by the lattice and the loop simulator. Tcl 8.4's command can store a C int where the inline opcode keeps a long. Tcl 9's scalar immediate can wrap where command dispatch widens. The candidate declines the exact cell result at those boundaries and preserves the 8.5 and 8.6 wide result. The compiler model witness checks the conservative Tcl 9 answer alongside its existing in-range and release-specific read controls.

`amount-splice.tcl` is a separate O100 mechanism on the baseline, recorded as whiteboard Q04.1. Tcl 9.0.5 and 9.1.0 print `value=9223372036854775808` with a variable increment amount. Substituting the literal `1` inside the bracket command selects the scalar immediate and prints `value=-9223372036854775808`. The rewrite selects a different opcode before the result is computed.

## Candidate verification

On `480040a73`, all 70 matching-profile and generic comparisons passed. The full matrix matched 192/210. The other 18 comparisons run a release-specific rewrite under a different Tcl release. The Tcl 8.5 and 8.6 local-procedure controls still fold to the positive bignum. The default Tcl 9 local-procedure control keeps the invocation. The in-range control still folds to `41`.

Both focused regressions passed, including `the_three_incr_models_agree`. The CLI regression at `40822da84` batches the same cases into one program per profile to keep the test fast. An independent source review found no blocking issue in the registry change.

Fresh CLI and settled LSP on `40822da84` agree on all 35 fixture and profile pairs in `candidate-probes.jsonl`. All 15 emitted CLI diagnostics also match the baseline after accounting for the replay's dialect directive. `probe.py` invokes both surfaces with `--require-fresh` and includes suppressed rows from the CLI.

The array element and dictionary increment controls independently preserve `9223372036854775808` under Tcl 8.5.19, 8.6.18, 9.0.5 and 9.1.0. All eight original and rewritten comparisons agree in stdout, empty stderr and successful exit.

## Registry witness follow-up

The existing registry suite on `40822da84` expected Tcl 9 scalar increments to always widen, and expected the old representation decline for Tcl 8.4 wide overflow. The focused runs reproduced both failures. The test-only commit `5295e0345` checks the dispatch-dependent decline on Tcl 8.4 and Tcl 9 and retains the Tcl 8.5 and 8.6 widening, the ordinary exact results, and the command-error controls. All 82 registry value-transfer tests passed.

## Clean merged verification

[PR #3223](https://github.com/bitwisecook/tcl-lsp/pull/3223) merged normally at `6c75172b9991a920e5dc052e250f8e19ba2136e5`. The merge tree is identical to tested head `5295e0345`. Both local gates and all eight [required CI checks](https://github.com/bitwisecook/tcl-lsp/actions/runs/50679811553) passed. The exact-head [review](https://github.com/bitwisecook/tcl-lsp/pull/3223#issuecomment-7894604930) was clean and there were zero review threads.

A detached worktree with its own empty target built `tcl-cli` and `tcl-lsp-server` using `source scripts/dev/agent-build-env.sh` and `cargo build --locked -p tcl-cli -p tcl-lsp-server`. The CLI reported `0.1.0+g6c75172b`. Run `replay.py` against its binary and the directory of `make ensure-tcl-deps` wrappers, then run `probe.py` against the merged worktree. `check-merged.py` validates the resulting receipts and freshness flags.

All 70 matching-release and generic cases match stdout, stderr, exit status, and the result through `source`. Across all 210 cases, 192 match and the 18 other outcomes use a release-specific rewrite under another Tcl release. The in-range Tcl 9 control still rewrites to `puts 41`. All 35 fresh diagnostic pairs match the baseline CLI and the settled LSP on the merge. C231 is verified complete. C167 remains on #2933 and the distinct operand substitution remains on #3222.

[Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2933#issuecomment-7894910123)

For Q00.22, the two array/dictionary fixtures were optimised again with the clean `6c75172b9` CLI and replayed under each matching Tcl from 8.5 through 9.1. All eight comparisons agree in stdout, stderr, exit status, and the result through `source`. Each direct run prints `9223372036854775808`. The process outcomes are in `merged-overflow-controls.jsonl`.

## Full local touched-crate suites

On `5295e0345`, whose tree equals the ordinary merge at `6c75172b9`, the full local suites passed with exit status zero. The run covered `tcl-cli` (516 passed), `tcl-compiler` (10,857 passed, six existing ignored tests), and `tcl-registry` (1,494 passed), including doctests. See [the test command and per-target results](touched-suites-summary.txt).
