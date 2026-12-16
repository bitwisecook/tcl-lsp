# #3026 / C233 and C236

Chunk 11 reproduced both controls on clean product commit `e48bf4fc39332b8492d8fa71a6932816fe841886`. The builds used `scripts/dev/agent-build-env.sh`, `cargo build --locked -p tcl-vm-cli -p tcl-cli -p tcl-lsp-server`, and `cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script`. `make ensure-tcl-deps` supplied Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

Run [array-search-members.tcl](../2936/controls/array-search-members.tcl) and [array-statistics.tcl](../2936/controls/array-statistics.tcl) under each matching `tclsh`, `tclvm --tcl-version <release>` and `run_script --quiet --tcl-version <release>`. [Raw baseline](baseline.json) records process output and status for all 30 executions.

All five native shells scan both keys, finish, refuse the retired handle and report two entries in four buckets. Both products refuse `startsearch` and `statistics` on every profile. TclVM 8.6 and later reach the missing qualified command. TclVM 8.4–8.5 and the standalone runner refuse the public member. Successful existence, size and sorted name controls agree. Fail-first fixture and native transcripts are pushed on `codex/2.2.8-11-3026` at `b26ca70`.

## Pre-PR replay

Fresh TclVM and standalone builds at `79723bea80dda5b835aa6322e1bbc02344952846` match stdout, stderr and process status in all 96 product comparisons. The matrix runs the two audit controls and `array_search_lifecycle.tcl` through file and stdin entry points against Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. The additional shells came from the archived reference releases' Tcl tags. The expanded fixture exercises independent cursors, handle reuse, mutation invalidation, array operation traces, aliased lookup, NUL hash collisions, bucket retention and undefined entries kept by a trace. [Replay](candidate-replay.json)

The fresh diagnostic CLI produced zero diagnostics on both audit controls in each of the five manifest profiles with `--require-fresh --show-suppressed`. The two fresh LSP runs settled with zero diagnostics. [CLI](candidate-probe.json) [Settled search](candidate-lsp-array-search-members.json) [Settled statistics](candidate-lsp-array-statistics.json)

The original standalone trace suite exposed a bad compound-name lookup during development. The split-first correction passed all nine trace oracle tests, thirteen release-surface tests and the standalone parity harness. The next regression showed the standalone runtime losing a physical undefined entry when an array read callback unset and retraced it. The fresh matrix includes that control and preserves the entry and its trace.

The existing standalone unset-callback differences on undefined elements are a #3013 follow-up. Both Tcl 9.0.5 and the candidate retire the search and return an unset error. Native Tcl reports a missing element, invokes the unset callback and clears the trace. It also invokes the callback when removing the whole array. Standalone reports a missing variable and retains the trace after explicit element unset. [Control](follow-up-unset-traces.tcl) [Native Tcl](follow-up-unset-tcl90.txt) [Standalone](follow-up-unset-standalone.txt)

[PR #3068](https://github.com/bitwisecook/tcl-lsp/pull/3068) was opened after `make prep-pr` and `make rust-check` passed on the exact head. The former passed all 30 smoke tests and the latter confirmed backing for all 393 core registry commands. The four workspace unit binaries built for the smoke tier passed 1,864 tests when run without the smoke filter.
