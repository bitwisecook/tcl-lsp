# Compiled-body probing for dict stores

Exact review of `074c504f8` found that a standalone `dict set` inside a procedure serialises its operands through the compiled-body predicate. The test introduces a pure dictionary with no string representation, stores it through a literal `dict set` in a procedure, and inspects the same value afterward. Before the fix the last representation assertion fails. The review benchmark fixture runs 30 stores with a 10 MB value. On the previous debug build, the literal head averaged 13.53 ms and the substituted head 0.30 ms per call. [Review](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r5000399576) · [Regression failure](dict-set-probe-red.log) · [Benchmark script](dict-store-large-value.tcl) · [Baseline timings](dict-store-large-value-074c504f8.log)

Candidate `a3ac5df210c0e1d6f6af45722160a29923030ff6` computes the existing compiled-body predicate for `dict for` and `dict map`. The successful store returns the original nested value while its string representation stays absent. [Regression pass](dict-set-probe-green.log)

Fresh `a3ac5df21` ran the literal store in 0.130 ms and the substituted head in 0.104 ms per call in the same debug probe. Timings are descriptive. The no-libtommath suite passes all 875 tests, including the new store regression. With libtommath absent, the workspace all-features doctest job passes all 53 doctests across 48 targets. [Candidate timings](dict-store-large-value-a3ac5df21.log) · [Fallback tests](fallback-summary.log) · [Doctests](workspace-doctests-summary.log)

Fresh TclVM and standalone at `a3ac5df21` preserve all 55 expected results across the five pins, including the mapped callbacks, the earlier dict and forward correction, and Q00.20's ordinary and mapped procedure controls. The fresh CLI retains W001 only after map restoration. [Pinned results and hashes](pinned-replay.json) · [CLI freshness probe](cli-probe.log)

Both local repository gates passed on `a3ac5df21`, and the standalone suite with the engine feature passed 1,067 tests. [Rust gate](rust-check-summary.log) · [PR gate](prep-pr-summary.log) · [Engine suite](engine-summary.log)

PR #3069 publishes `a3ac5df210c0e1d6f6af45722160a29923030ff6` on `rust` `fcdd6e7e4d80b32c6e5aba38ec47f59e747242c2`. Exact replacement CI and review were requested. The Q10.6 runtime merge order is held for the #3222 clean merged replay. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50792698984) · [Review request](https://github.com/bitwisecook/tcl-lsp/pull/3069#issuecomment-7910848599)
