# Child alias operations

The reported child creation, listing and invocation now use the same registration owner as [#2269](../2269/README.md). The shared fixture also covers description, prefix arguments, deletion using the original token after rename, missing-token and missing-interpreter errors, and the 8.4/8.5 child alias usage spelling.

The complete shell-parity suites of both runtimes passed on `a60508672` with file and stdin entries built from Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. All four archived TclVM cross-interpreter alias tests passed. The child fixture and expectations are `rust/tcl-vm/tests/data/tclsh_parity/child_alias_tokens.{tcl,expect}` on the shared `codex/2.2.8-10-2269` work branch.

The combined alias candidate is published at [PR #3214](https://github.com/bitwisecook/tcl-lsp/pull/3214). Its fresh TclVM and standalone products match the original #2275 witness on Tcl 8.4 through 9.1, including the separate Tcl 9.0.4 patch release. The [current exact receipt](../2269/README.md#current-product-verification) covers both issues.

## Safe child clock review

[Review of PR #3214](https://github.com/bitwisecook/tcl-lsp/pull/3214#discussion_r4992837206) found that standalone safe-child bootstrap bypasses the token index when it installs `clock`. The fresh published runner at `db6235927` reproduces the missing token on Tcl 8.5 through 9.1. Tcl 8.4 exposes the command without listing it as an alias, and querying or removing it as an alias yields the recorded refusals. Fail-first `7d08d09e7` exercises visibility, both alias listings and describe forms, the target path, and retirement.

The TclVM comparison also records a separate baseline difference. TclVM installs its own visible `clock` and does not expose the `interp target` subcommand. [Exact standalone control](safe-clock-review/safe-clock-alias-result.tcl) [Native and standalone results](safe-clock-review/safe-clock-token-db6235927-red.log) [TclVM baseline results](safe-clock-review/safe-clock-db6235927-red.log)
