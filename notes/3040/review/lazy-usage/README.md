# Standalone ensemble operand stringification

[Review](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r4998727080) found that C241 routed `dict size` through an ensemble rewrite that read and copied every operand's string representation before dispatch. The regression test creates a dictionary with only an internal representation, checks the size through `dict`, and checks the original dictionary again. It fails at the last check on `ceee2a3b0`. On `3d4657b92` it passes with all 788 standalone library tests.

The outermost rewrite holds references to the original Tcl objects, including the resolved spelling for an abbreviated subcommand. A chained rewrite adjusts the prefix counts. Usage formatting reads only the prefix it prints. Dict members and TclOO forwards share this record.

Build `run_script` in the isolated worktree for each revision with the pinned Tcl 9.0.5 libtommath and `cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script`. Run `run_script --quiet --tcl-version 8.6 dict-size-large-value.tcl` on both builds. Three debug samples at 100 iterations each put `dict size` at 2.87–3.13 ms on `ceee2a3b0` and 0.118–0.158 ms on `3d4657b92`. The timing samples are descriptive. The regression test checks string-representation state without a time threshold.

[Regression failure](dict-lazy-rewrite-red.log) · [Regression pass](dict-lazy-rewrite-green.log) · [Benchmark fixture](dict-size-large-value.tcl) · [Before](dict-size-large-value-ceee2a3b0.log) · [After](dict-size-large-value-3d4657b92.log)

Fresh `tclvm`, `run_script` and `tcl` from `3d4657b92` reproduced all expected stdout, stderr and exit statuses across 55 executions of the original, callback, alias, cancellation and procedure controls on the five reference pins. The existing Tcl 8.4 ensemble refusal and TclVM usage wording remain recorded in the expected output. The freshness-checked CLI reproduces the three diagnostics on the original fixture, with W001 only after map restoration. The `--features engine` standalone suite passes all 1,066 tests.

[Exact five-pin matrix and binary hashes](dict-lazy-rewrite-pinned.json) · [Fresh CLI](dict-lazy-rewrite-cli-probe.log) · [Standalone suite](dict-lazy-rewrite-standalone-full-summary.log)
