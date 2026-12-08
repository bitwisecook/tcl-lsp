# Fresh product baseline

Product commit `c4a93f80bf91ed98f36fa235b3e21014858e99d1`. The CLI and server were built with `cargo build -p tcl-cli -p tcl-lsp-server` in the isolated product checkout. SHA-256 for `target/debug/tcl` is `ef89c13332e35c075aeca62e59f4764eb2557d6fb5f102ba86a5466fcb5acbfb`. SHA-256 for `target/debug/tcl-lsp-server` is `2be79a8c6ee520f4ebbdef240d5faf900145be3bb399695ddad6adfa6b7e5a81`.

`make ensure-tcl-deps` built or located 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 using the `rust` manifest. For each release line:

```sh
target/debug/tcl opt --profile full --dialect "tcl$release" exact.tcl > opt.tcl
"$tclsh" exact.tcl
"$tclsh" opt.tcl
"$tclsh" result.tcl exact.tcl
"$tclsh" result.tcl opt.tcl
```

All five original runs printed `foo\nSHADOW\n`. All five optimised runs printed `SHADOW\nSHADOW\n`. Both sets exited zero with empty stderr. The sourced-script completion and result were `0 {}` for every run. `exact-9.0.opt.tcl` records the O103 replacement in `p`.

The fresh CLI probe used `--show-suppressed --oracle --require-fresh`. It found W113 at CLI `line1:col1` 3:6, with the optimiser reported as off on that diagnostic surface. Settled LSP on `tcl8.6` and `tcl9.0` reported W113 at `line0:col0` 2:5 through 2:11, highlighting `string`. The raw JSON captures the probe arguments, positions and freshness.

```sh
TCL_LSP_REQUIRE_TCLSH=1 cargo test -p tcl-cli --test value_transfers_cli opt_preserves_procedure_binding_at_each_call -- --exact
```

With the test applied and product sources unchanged, the test failed at the exact reported difference on the first reference line, Tcl 8.4.20. See `regression-red.txt`.

## Candidate validation

The first shared binding-replay candidate passed the 11-case CLI regression under all five pinned releases (55 original and optimised comparisons). This included the exact report, rooted and namespace forms, a caught invalid definition, early undefined calls, fallback through a conditional local declaration, and positive plain and fully qualified folds. A follow-up shared owner review found that the proof also needed to distinguish the retained body from another definition under the same name, account for absent bindings even when the unknown handler is removed, and guard direct calls in the value solver. Those refinements are in the current branch and the full CLI suite is running.

An independent check of the first candidate on Tcl 8.6.18 and 9.0.5 recorded these original and optimised outputs. All exited zero with empty stderr.

| Program | stdout |
| --- | --- |
| `proc answer {} {return 42}; eval {proc answer {} {return 99}}; puts [answer]` | `99` |
| `proc p {} {answer; return 7}; puts [catch {p}]; proc answer {} {return 42}; puts [p]` | `1` then `7` |
| `rename ::unknown {}; if {[pid] < 0} {proc answer {} {return 42}}; puts [catch {answer}]` | `1` |

The first candidate CLI SHA-256 was `10ff2e31c37fa4fa682525404eb2e24843712f80995df7ee32f0ddfabe558952`; Sol reviewed the compiler and Terra reran the controls.

## Compiler suite

All 69 compiler harnesses completed, with 10,510 passed and 6 existing ignored. The first full run stopped at the WASM codegen harness because Wasmtime could not create `/home/agent/.cache/wasmtime` on the read-only filesystem. Setting its standard cache root to `/workspace/tcl-lsp-audit-tools/xdg-cache` repaired the dependency. All 46 WASM codegen tests, the later executable WASM, real-link and tier harnesses, and all seven doctests passed. The real-link tests used pinned Wasmtime 51.0.1 and wasi-sdk 34.0 with the required runtime link check enabled.

## Final source replay

The fresh CLI compiled in the product worktree from the final source patch matched original and optimised stdout, stderr, result and exit status in all 60 comparisons over five pinned Tcl releases. The issue's program prints `foo\nSHADOW\n`. C117 prints `SHADOW\n` on Tcl 8.4.20, where the local command is unavailable, and `42\n` on Tcl 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Both complete normally with an empty result. The focused C117 CLI test also passed with all reference interpreters required. The fresh CLI diagnostic probe reports the expected W113 at CLI `line1:col1` 3:6 for both dialects.

```sh
python3 notes/2398/session/replay.py /workspace/tcl-lsp-audit-session /workspace/tcl-lsp-audit-tools/bin
TCL_LSP_REQUIRE_TCLSH=1 cargo test -p tcl-cli --test value_transfers_cli opt_preserves_local_registry_command_over_global_procedure -- --exact
```

The JSON receipts record the CLI SHA-256 and full output. The full CLI suite and the push gates are pending.

The complete final `cargo test -p tcl-cli` run passed 254 tests, including both #2398 product regressions. A final product build and settled LSP probes are running before `make rust-check` and `make prep-pr`.

`make rust-check` passed after correcting Clippy’s redundant-field and function-length findings. The extraction stays in the binding owner and preserves the tested operations. Workspace Clippy, offline X.509 checks, standalone runtime Clippy, shared-owner checks and generated-file drift checks all passed. A fresh product rebuild and `make prep-pr` are running.

The second `cargo build -p tcl-cli -p tcl-lsp-server`, after the lint refactor, again matched all 60 C Tcl comparisons. `production-replay.json` records the final CLI hash and complete results. Fresh, settled LSP for Tcl 8.6 and 9.0 publishes W113 on `string` from 0-based 2:5 to 2:11. `make prep-pr` has reached the targeted smoke build.

`make prep-pr` completed code generation, formatting, frontend checks and all 30 smoke tests. GitHub PR #2775 targets `rust` with one commit at `bc73e1513e6a8dace651674825b87074a85f478e`. CI, review, and merge are pending.

The active worktree rebuilt `bc73e1513e6a8dace651674825b87074a85f478e` after `prep-pr` regenerated assets. The committed CLI produced the original output, empty stderr, normal exit and empty result on every pinned release. The two `--require-fresh` settled LSP probes and the CLI diagnostic probe passed. The committed binary hashes and raw probe JSON are alongside this note. The [PR](https://github.com/bitwisecook/tcl-lsp/pull/2775) is awaiting its exact-head code review and [CI run](https://github.com/bitwisecook/tcl-lsp/actions/runs/48073132537).

The [GitHub code review](https://github.com/bitwisecook/tcl-lsp/pull/2775#issuecomment-7518847583) completed for the exact PR head with no findings. Review-thread and review APIs returned no entries. The post-commit `cargo test -p tcl-compiler --lib command_binding::tests` passed 76 tests. CI is still running.

## Upstream advance

During review, PR #2774 merged #2425 on rust at `dad8f4d03`. A merge-tree check found a conflict in the CLI test fixture. The rebase preserved both regression sets and uses the upstream `run_tclsh_file` helper with `C.UTF-8`. The patch range diff shows that helper reuse as the only change to the #2398 patch. `0861f4a73` is the single rebased commit. Combined CLI controls and both pre-push gates are pending before the PR head is updated. The previous PR review applies to `bc73e1513`.

The rebased CLI at `0861f4a73` again matched stdout, stderr, result and exit status in all 60 comparisons across five pinned releases. The shared test helper retained the upstream locale setting. `cargo test -p tcl-cli --test value_transfers_cli opt_preserves_` passed all four controls, including the merged interpolation regression. The `--require-fresh --show-suppressed` CLI diagnostic probe passed. Local push gates are rerunning on the rebased tree.
