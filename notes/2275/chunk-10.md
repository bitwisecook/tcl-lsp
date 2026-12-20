# Child alias operations

The reported child creation, listing and invocation now use the same registration owner as [#2269](../2269/README.md). The shared fixture also covers description, prefix arguments, deletion using the original token after rename, missing-token and missing-interpreter errors, and the 8.4/8.5 child alias usage spelling.

The complete shell-parity suites of both runtimes passed on `a60508672` with file and stdin entries built from Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. All four archived TclVM cross-interpreter alias tests passed. The child fixture and expectations are `rust/tcl-vm/tests/data/tclsh_parity/child_alias_tokens.{tcl,expect}` on the shared `codex/2.2.8-10-2269` work branch.

The combined alias candidate is published at [PR #3214](https://github.com/bitwisecook/tcl-lsp/pull/3214). Its fresh TclVM and standalone products match the original #2275 witness on Tcl 8.4 through 9.1, including the separate Tcl 9.0.4 patch release. The [current exact receipt](../2269/README.md#current-product-verification) covers both issues.

## Safe child clock review

[Review of PR #3214](https://github.com/bitwisecook/tcl-lsp/pull/3214#discussion_r4992837206) found that standalone safe-child bootstrap bypasses the token index when it installs `clock`. The fresh published runner at `db6235927` reproduces the missing token on Tcl 8.5 through 9.1. Tcl 8.4 exposes the command without listing it as an alias, and querying or removing it as an alias yields the recorded refusals. Fail-first `7d08d09e7` exercises visibility, both alias listings and describe forms, the target path, and retirement.

The TclVM comparison also records a separate baseline difference. TclVM installs its own visible `clock` and does not expose the `interp target` subcommand. [Exact standalone control](safe-clock-review/safe-clock-alias-result.tcl) [Native and standalone results](safe-clock-review/safe-clock-token-db6235927-red.log) [TclVM baseline results](safe-clock-review/safe-clock-db6235927-red.log)

The targeted regression first failed on Tcl 8.5 at `7d08d09e7`. The correction `3f5787ac1` uses the existing standalone alias registration owner from Tcl 8.5 onward. All 23 focused interpreter tests pass. Fresh standalone matches C Tcl on all 12 file and stdin comparisons, including Tcl 9.0.4. Both release gates are pending before updating #3214. [Test failure](safe-clock-review/safe-clock-targeted-red.log) [Focused suite](safe-clock-review/safe-clock-owner-3f5787ac1.log) [Fresh products](safe-clock-review/safe-clock-green-3f5787ac1.json) [Saved review commits](safe-clock-review/review-wip.mbox)

The whole alias matrix also repeats 96/96 exact comparisons with the fresh standalone runner at `3f5787ac1` and the TclVM binary from `db6235927`. TclVM, CLI and shared command source are identical between these commits. [Alias matrix](safe-clock-review/alias-review-pinned-3f5787ac1.json)

A CLI rebuilt by the smoke target at `3f5787ac1` passes `tcl_probe.py --require-fresh` on both issue controls with zero diagnostics. The candidate Rust gate also passes with all 393 command backings. [#2269 fresh CLI](safe-clock-review/alias-cli-2269-3f5787ac1.log) [#2275 fresh CLI](safe-clock-review/alias-cli-2275-3f5787ac1.log) [Rust gate](safe-clock-review/rust-check-3f5787ac1.txt)

Both exact local release gates passed at `3f5787ac1`, including all 30 smoke tests and backing for all 393 commands. [Prep-pr](safe-clock-review/prep-pr-3f5787ac1.txt)

The current #3214 CI failed `make runtime-rust-test-no-tommath` in the safe-child clock test because the fixture evaluated `expr`, which that build does not register. The test-only checkpoint `c90bca8d5` counts returned alias tokens with list commands. All 873 tests pass without libtommath and the rewritten reference fixture matches the previous output on five native releases. The release gates are pending before updating the PR. [Red](safe-clock-review/no-tommath-red-a2c9ac644.txt) [Green](safe-clock-review/no-tommath-green-c90bca8d5.txt) [Native control](safe-clock-review/safe-clock-no-expr-control.tcl)

The exact local gates at `c90bca8d5` passed, including all 30 smokes and backing for all 393 commands. The smoke-built CLI is fresh and reports zero diagnostics on both issue controls. Published `ccdd83d90` in #3214 with `rust` at `db753102c` under Q05.5. The incoming compiler files leave the alias paths unchanged. GitHub checks and renewed exact review are running. [Rust gate](safe-clock-review/rust-check-c90bca8d5.txt) [Smoke gate](safe-clock-review/prep-pr-c90bca8d5.txt) [#2269 fresh CLI](safe-clock-review/alias-cli-2269-c90bca8d5.log) [#2275 fresh CLI](safe-clock-review/alias-cli-2275-c90bca8d5.log) [Incoming paths](safe-clock-review/portability-upstream-c90bca8d5.paths) [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50639714934)

All eight required CI checks and the exact review passed at `ccdd83d90`. The review threads are resolved. Current `rust` was `db753102c` when readiness was checked. The Q10.6 hold keeps this PR behind C241 and #2349. Recheck the base at the eligible turn and replay the merge from a clean build. [Required checks](safe-clock-review/ci-ccdd83d90.tsv) [Review threads](safe-clock-review/pr-3214-threads-ccdd83d90.json)
