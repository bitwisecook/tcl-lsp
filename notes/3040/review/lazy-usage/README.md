# Standalone ensemble operand stringification

[Review](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r4998727080) found that C241 routed `dict size` through an ensemble rewrite that read and copied every operand's string representation before dispatch. The regression test creates a dictionary with only an internal representation, checks the size through `dict`, and checks the original dictionary again. It fails at the last check on `ceee2a3b0`. On `3d4657b92` it passes with all 788 standalone library tests.

The outermost rewrite holds references to the original Tcl objects, including the resolved spelling for an abbreviated subcommand. A chained rewrite adjusts the prefix counts. Usage formatting reads only the prefix it prints. Dict members and TclOO forwards share this record.

Build `run_script` in the isolated worktree for each revision with the pinned Tcl 9.0.5 libtommath and `cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script`. Run `run_script --quiet --tcl-version 8.6 dict-size-large-value.tcl` on both builds. Three debug samples at 100 iterations each put `dict size` at 2.87–3.13 ms on `ceee2a3b0` and 0.118–0.158 ms on `3d4657b92`. The timing samples are descriptive. The regression test checks string-representation state without a time threshold.

[Regression failure](dict-lazy-rewrite-red.log) · [Regression pass](dict-lazy-rewrite-green.log) · [Benchmark fixture](dict-size-large-value.tcl) · [Before](dict-size-large-value-ceee2a3b0.log) · [After](dict-size-large-value-3d4657b92.log)

Fresh `tclvm`, `run_script` and `tcl` from `3d4657b92` reproduced all expected stdout, stderr and exit statuses across 55 executions of the original, callback, alias, cancellation and procedure controls on the five reference pins. The existing Tcl 8.4 ensemble refusal and TclVM usage wording remain recorded in the expected output. The freshness-checked CLI reproduces the three diagnostics on the original fixture, with W001 only after map restoration. The `--features engine` standalone suite passes all 1,066 tests.

[Exact five-pin matrix and binary hashes](dict-lazy-rewrite-pinned.json) · [Fresh CLI](dict-lazy-rewrite-cli-probe.log) · [Standalone suite](dict-lazy-rewrite-standalone-full-summary.log)

## Dict and TclOO forward controls

The supplemental representation check requested in Q00.26 exposed a second eager read in TclOO. `3d4657b92` kept the dictionary's cached representation during direct `dict size` on 8.6, 9.0 and 9.1. A forward to `::tcl::dict::size` still generated a string representation when the dispatcher prepared `info level` words for a method body. `1cfdbe5f9` defers that formatting until a method body runs. The direct and forwarded calls now return 1 and leave the same dictionary with no string representation on all three releases. The updated regression and all 1,066 repository standalone tests pass, plus the supplemental representation check.

The final synced `1553a9255` standalone matches the five C Tcl pins on direct abbreviation, explicit nested usage, supplied operands and chained dict aliases. All ten runs also match `ceee2a3b0` for stdout, stderr and exit status. With both the outer and inner ensemble keywords abbreviated, C Tcl expands `exe` to `execute` on 8.5 through 9.1. Both standalone revisions use the original `exe` spelling for that inner keyword. This ordinary nested-ensemble wording is recorded alongside the post-RC #3005 usage follow-up. Keep the Q00.20 ordinary and mapped procedure rows in the clean C241 replay.

[Supplemental representation probe](chunk_10_lazy_rewrite_probe.rs) · [Forward failure on the first correction](lazy-rewrite-success-3d4657b92.log) · [Direct and forward success](lazy-rewrite-success-final.log) · [Nested usage fixture](lazy-rewrite-usage.tcl) · [Ten pinned comparison rows](lazy-usage-final-pinned.json)

Fresh TclVM, standalone and CLI builds of `1553a9255a4e2c8ff143698b7af3080d3f877491` reproduce all 55 expected replay rows on the five pins. The fresh diagnostic probe retains W001 at the restored-map call. This includes Q00.20's ordinary and mapped-procedure results, both callback fixtures in file and stdin modes, and the recorded Tcl 8.4 refusal diagnostics.

[Synced replay and binary hashes](dict-lazy-rewrite-final-pinned.json) · [Fresh CLI on the synced head](dict-lazy-rewrite-final-cli-probe.log) · [Suite with the supplemental TclOO probe](dict-lazy-rewrite-final-standalone-summary.log)

Both local gates passed on published `1553a9255` at base `fcdd6e7e4`. `make rust-check` confirms all 393 command backings. `make prep-pr` passes all 30 smoke tests. The gate ran after a clean build with `CARGO_PROFILE_TEST_DEBUG=0` for the workspace disk limit. The inline performance thread is resolved and renewed exact-head CI and review are pending. [Published fix and results](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r4999515014) · [Renewed review](https://github.com/bitwisecook/tcl-lsp/pull/3069#issuecomment-7908398289)
