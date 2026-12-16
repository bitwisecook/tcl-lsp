# #3029 / C235 background-error delivery

The [reported control](../2936/controls/default-bgerror-control.tcl) failed on fresh builds from `2ecf049ad298577b935e6de13dbcb55c83ddc4e9`. On Tcl 8.5–9.1 TclVM returned the default prefix and called the legacy procedure, but omitted the second event with a configured handler. The standalone runtime returned an empty default prefix and omitted the first event. Both fail-first tests at `439e41bb3` failed at the expected callback assertions. The standalone build used the pinned Tcl 9.0.5 libtommath sources.

The candidate at `ab9984f6b` schedules reports as an internal idle event, keeps the event's return options, and delivers each report through the handler selected at delivery time. The default handler publishes the error globals and calls `bgerror` with the message. Custom prefixes receive the message and return-options value. The Tcl 8.4 control continues to call the legacy procedure.

## Candidate execution comparisons

The fresh binaries ran the [reported control](../2936/controls/default-bgerror-control.tcl), [prefix/options and child controls](bgerror-variants.tcl), and [idle ordering control](bgerror-idle.tcl) against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Of 30 comparisons, 28 matched byte for byte, including stderr and exit status. The remaining two are the Tcl 8.4 exact report, where each runtime gives its pre-existing shorter invalid-option list, then prints the same `default-delivery {{default first}}` with exit 0 and empty stderr.

The report prints this on 8.5–9.1.

```text
default-query 0 ::tcl::Bgerror
default-delivery {{default first}}
custom-query record
custom-delivery {{default first} {custom second 1}}
```

All 15 focused TclVM event tests and all four focused standalone event tests passed on the candidate.

## Replay

From the product worktree, use the reference binaries from `make ensure-tcl-deps`. Confirm each shell's `info patchlevel` before using it. Build the product binaries with an isolated target directory and the same pinned libtommath sources.

```sh
source scripts/dev/agent-build-env.sh
cargo build --locked -p tcl-vm-cli --bin tclvm
TCL_TOMMATH_DIR="$PWD/tmp/tcl9.0.5/libtommath" \
    cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script
tclsh9.0 "$fixture"
"$CARGO_TARGET_DIR/debug/tclvm" --tcl-version 9.0 "$fixture"
"$CARGO_TARGET_DIR/debug/examples/run_script" --quiet --tcl-version 9.0 "$fixture"
```

## Synced release gates

`make rust-check` and `make prep-pr` passed on `d01313a67` with `rust` at `32922c361`. All 30 smoke tests passed. Full touched suites and the refreshed product probe are underway.

## Pull request

The full `tcl-cmd-core` and TclVM suites passed on `d01313a67` with 2,002 tests, including WASM coroutine coverage. All 1,037 standalone tests passed, including idle delivery of a destructor error. Fresh products matched [28 of 30 pinned executions](pr-3054-comparison.txt) by stdout, stderr and status. Both legacy option refusals retained the runtimes' existing advertised option lists. The freshly built Tcl 9.0 command-line probe reported zero diagnostics with `--require-fresh --show-suppressed`.

[PR #3054](https://github.com/bitwisecook/tcl-lsp/pull/3054) targets `rust` from `56a15c77d`. That head merges `2ae591305` under whiteboard decision Q15.1. The upstream changes leave the C235 owners and declared gate inputs untouched. The PR carries the full `d01313a67` verification and runs CI on the updated base. Review and merged replay are pending.

## Interpreter-tree event pump

The [PR review](https://github.com/bitwisecook/tcl-lsp/pull/3054#discussion_r4948264355) found that parent `update` missed the child's background errors. Both products failed the new five-pin [control script](review/child_background_events.tcl) at `f31b5a1ca`. The [pinned transcript](review/child_background_events.expect) covers bidirectional pumping, per-interpreter event-ID visibility, cancellation and pending callbacks across a bare `after ms`.

The work branch `codex/2.2.8-10-3029-review` shares timer and idle order across the tree and routes each event back to its registration interpreter. Interpreter-local operations still resolve only the origin's own events. The default background handler remains selected at idle delivery, and implicit TclVM object teardown uses the same reporting queue. The refreshed five-pin parity harnesses and focused TclVM event tests passed at `fe3e15648`. Refreshed release gates are pending.

Both local gates passed on `992d3cf4b`, with all 30 smoke tests and matching WASM backing for 393 commands. `df8c1cdb9` merges `566b5b4cf` under Q05.5. The upstream changes leave the C235 paths untouched. [PR #3054](https://github.com/bitwisecook/tcl-lsp/pull/3054) has the gated update, [resolved review thread](https://github.com/bitwisecook/tcl-lsp/pull/3054#discussion_r4950192314), [exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49858751764) and [review request](https://github.com/bitwisecook/tcl-lsp/pull/3054#issuecomment-7779592753).

Fresh products built from `df8c1cdb9` match 38/40 stdout, stderr and status comparisons across Tcl 8.4.20 through 9.1.0, including all ten tree-event comparisons. Both Tcl 8.4 products still refuse `interp bgerror` with their existing supported-option lists and deliver the default background error exactly. The Tcl 9.0 diagnostic probe used `--require-fresh --show-suppressed` and returned zero diagnostics. Exact-head review completed without findings. CI remains in progress. [Raw comparisons](review/fresh-df8c1cdb9.json) [Fresh CLI probe](review/fresh-probe-df8c1cdb9.log) [Product hashes](review/products-df8c1cdb9.sha256)

## Merged replay

All eight required checks and exact-head review passed. The ordinary merge landed at [`5fef6418a`](https://github.com/bitwisecook/tcl-lsp/commit/5fef6418a5dbaa343c64191c5fb7baa8a9b7028f). The clean replay is building in a separate checkout with the same five pins. Issue #3029 remains open pending the replay. [CI checks](review/ci-df8c1cdb9.tsv) [Review receipt](review/review-df8c1cdb9.txt)

The clean merged replay completed successfully on `5fef6418a`. Both runtimes match all ten interpreter-tree event comparisons. The full matrix matches 38/40 exactly, with the two recorded Tcl 8.4 refusal-list differences. The CLI freshness probe reports zero diagnostics. [Merged receipt](merged/README.md) [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3029#issuecomment-7780615733)
