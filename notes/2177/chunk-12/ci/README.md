# #2177 CI follow-up

PR #3049's first run at `1087e1f89` had clean Codex review and a passing `pr-gate`. The full Rust suite failed on a stale registry assertion. The test defined the core command set using Tcl 9.0 availability and then rejected the shipped runtime backing for `case`, which is available in Tcl 8.4–8.6. Both earlier workspace-root report tests passed in CI. [Shard 5](https://github.com/bitwisecook/tcl-lsp/actions/runs/49817609797/job/153491417577)

The follow-up at `e96cb9fab` checks the same backing invariant across the supported Tcl releases. Tcl 8 `case` availability and execution already have explicit file and stdin coverage in the shared runtime fixture. The [patch](registry-sweep.patch) is recorded here while the exact-head gates run, before this open PR branch can be pushed.
