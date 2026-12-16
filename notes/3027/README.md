# #3027 / C234 interpreter cancellation

The [reported control](../2936/controls/interp-cancel-control.tcl) failed on fresh TclVM and standalone builds of `2ecf049ad298577b935e6de13dbcb55c83ddc4e9`. On 8.6, 9.0 and 9.1 both rejected `interp cancel child` as a bad option and printed `child 0 ready`. Both release-gated regressions at `b35ac2a91` failed at the 8.6 case for that reason.

The candidate on `codex/2.2.8-10-3027` uses each interpreter's existing evaluation and descendant-path owners and shares the cancellation flags, message, error-code construction and option parsing in `tcl-cmd-core`. The runtime dispatch tables use the existing registry availability row for `interp cancel`.

## Candidate execution comparisons

Fresh TclVM and standalone binaries at `0e3be977e` agreed with Tcl 8.6.18, 9.0.5 and 9.1.0 in all 24 stdout, stderr and exit-status comparisons across the four scripts. This includes custom messages and structured codes, option errors, repeated requests, nested paths, deferred delivery, active re-entry, `-unwind`, and the next evaluation after each cancellation. The reported control printed empty stderr and exited 0 on all three releases.

```text
cancel 0 {}
child 1 {eval canceled}
```

On Tcl 8.4.20 and 8.5.19 both runtimes still refused the option and printed `child 0 ready` with empty stderr and status 0. The option-list text differs from C Tcl because each runtime lists its available members. That difference reproduces on the baseline.

## Replay

From the product worktree, use the reference binaries prepared by `make ensure-tcl-deps`. Confirm `info patchlevel` for each Tcl shell. Build `tclvm` and the standalone runner in the current worktree with its isolated target directory.

```sh
source scripts/dev/agent-build-env.sh
cargo build --locked -p tcl-vm-cli --bin tclvm
cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script
```

Run the reported control on all five releases. Run [variants](interp-cancel-variants.tcl), [descendant and re-entry cases](interp-cancel-depth.tcl) and [unwind cases](interp-cancel-unwind.tcl) on 8.6, 9.0 and 9.1.

```sh
tclsh9.0 "$fixture"
"$CARGO_TARGET_DIR/debug/tclvm" --tcl-version 9.0 "$fixture"
"$CARGO_TARGET_DIR/debug/examples/run_script" --quiet --tcl-version 9.0 "$fixture"
```

## PR candidate

[PR #3050](https://github.com/bitwisecook/tcl-lsp/pull/3050) targets `rust` from `ba89ac272`. Both release gates passed on that synced head. The fresh TclVM and standalone builds repeated all 24 applicable comparisons and preserved the four legacy refusals. The fresh Tcl 9.0 diagnostic probe returned zero diagnostics and one suppressed optimiser entry. The full touched suites passed before syncing the two BIG-IP-only upstream changes, with 2,002 shared-command and TclVM tests and 1,037 standalone tests, including the WASM coroutine tests. CI and review are pending.

## Review replay

[Review](https://github.com/bitwisecook/tcl-lsp/pull/3050#discussion_r4947450468) found a one-shot cancellation escaping the handler of an existing invocation error. On the first PR head, both products report `canceled` when a parent alias cancels the child and then raises `original`. The Tcl 8.6.18, 9.0.5 and 9.1.0 oracles continue through the catch with `1 original` and `PARENT ORIGINAL`. The shared regression also checks Tcl return and custom completion codes.

The `e1270367c` products consume the one-shot signal for the existing exception. The separate unwind control covers catch stores, skipped handler bodies, and `try`'s `-during` chain received by the parent. Both fresh products match Tcl's stdout, stderr and status in all 20 new comparisons on the five pinned releases. Both products also repeat the 24 original exact comparisons and the four legacy option refusals. [Exceptional completions](review/interp_cancel_completion.tcl) [Unwind options](review/interp_cancel_unwind_options.tcl) [Raw replay](review/results.json)

The [review reply](https://github.com/bitwisecook/tcl-lsp/pull/3050#discussion_r4947887148) records the follow-up and the thread is resolved. Exact-head local gates and CI are pending.

## Compiled exception ranges

Both local gates and all eight required CI checks passed on `e1270367c`. Its re-review found that an unwind cancellation skipped too late in a procedure's compiled `catch`. The [control](review/interp_cancel_compiled_catch.tcl) distinguishes compiled literal and substituted bodies from computed catch names and result variable names. On all three supporting releases, C Tcl propagates the original alias error through compiled catches and try ranges with no result-variable writes. An invoked catch performs the writes and then propagates cancellation. The control also checks ordinary one-shot cancellation in a literal range and a child canceling itself. [Fresh red comparisons](review/compiled-cancel-baseline.json) reproduced differences in both runtimes. The separate `codex/2.2.8-10-3027-review` branch contains the fail-first vector at `1d9b7dcff`.

Fresh products on the review branch match all 30 five-pin comparisons across the [compiled-range and invocation control](review/interp_cancel_compiled_catch.tcl), the prior exceptional completions and the unwind options. The nested control confirms that one-shot cancellation in a separate procedure leaves the enclosing catch eligible. `c3be4e681` implements the shared cancellation check on compiled exceptional completion. The expanded control and runtime contract are pushed at `b87fe99e5`. Both release gates are pending on the review branch. [Candidate comparison](review/compiled-cancel-candidate.json)

The additional [try phase control](review/interp_cancel_compiled_phases.tcl) pins ordinary and unwind cancellation across nested inline branches, loop completions and exceptions from handlers and finally. [Fresh red comparisons](review/compiled-phases-baseline.json) reproduced differences in both runtimes. Execution tracing on catch keeps it on the invoked path. The earlier standalone candidate missed that case on Tcl 8.6–9.1. [Traced catch baseline](review/compiled-trace-baseline.json)

On `0ad90f309`, there are 40/40 fresh stdout, stderr and status matches across Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The review work branch then merged `rust` `df34b7b46` at `f7e104eda` for the release gates. The Tcllib provider merge does not touch the runtime exception owners. [Final review comparison](review/compiled-cancel-final.json)

Clippy required extracting the catch completion settlement from the unwind path at `ff7b0e59b`. Both `make rust-check` and `make prep-pr` then passed, with 30 smoke tests and matching WASM backing for all 393 core commands. Under whiteboard Q05.5, the candidate merged the disjoint upstream `3cc1251de` and fast-forwarded [PR #3050](https://github.com/bitwisecook/tcl-lsp/pull/3050) to `3f4b190c2`. [Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49856494527) and [review](https://github.com/bitwisecook/tcl-lsp/pull/3050#issuecomment-7779309558) are running.

## Nested inline exception ranges

[Review of `3f4b190c2`](https://github.com/bitwisecook/tcl-lsp/pull/3050#discussion_r4950105302) found that ordinary cancellation skipped only the innermost compiled catch. The [pinned witness](review/interp_cancel_inline_stack.tcl) distinguishes nested inline catches and try from an enclosing catcher across a procedure or eval boundary. All three C Tcl releases with cancellation propagate `original` through the entire inline unit and skip its stores and finally body. Fresh runtime products at `12ddb947c` incorrectly catch it within the inline unit on all three supported releases. The [baseline transcripts](review/inline-stack-baseline.json) show 4/10 exact matches, all on the two legacy pins. A separate eval compiles its own catch under all three supporting releases when its result and option names are locals of the procedure frame. Native disassembly confirms that boundary.

Fresh products carrying `f5c69f82a` and the TclVM settlement refactor in `550cb5e09` match all 50 comparisons across the five pinned releases. Both runtimes preserve the skipped-handler state across inline catches and try phases. A procedure or eval starts a distinct bytecode unit and its caller may catch the original error. TclVM uses the existing semantic eval region when its own compiler inlines that script. The standalone runtime uses the shared compiled-local table on Tcl 9 as well as 8.6. Exact release gates are pending on the review branch. [Candidate transcripts](review/inline-stack-candidate.json)

The expanded eval and while control compares another ten runs. Both products match the five pins for nested, computed and repeated eval boundaries, and a pending cancellation in an inline while body. [Control](review/interp-cancel-eval-controls.tcl) [Transcripts](review/interp-cancel-eval-controls.json)

C235 merged at `5fef6418a` while the earlier C234 gate was running. The review branch synced at `3befa5bfb` and retains both cancellation and background-error state. Fresh products match all 70 transcript comparisons for the C234 review controls, expanded eval checks and shared C235 child-event control. The local gates restarted on this head. [Synced product results](review/synced-products-3befa5bfb.json)

The original cancellation control, variants, depth and unwind fixtures also replayed on the synced products. All 24 supporting-release runs match exactly. Both products match the Tcl 8.4 and 8.5 refusals with their existing supported-option lists. The exact Rust gate passed on `3befa5bfb`, with zero disagreements across 393 backing entries. [Original replay](review/original-controls-3befa5bfb.log)

Both local gates passed with all 30 smokes on `3befa5bfb`. The freshly rebuilt CLI reports zero diagnostics and one suppressed optimiser entry for the original control. `c92407b0a` corrects the implementation lists in the design guide. The review branch is pushed and the warm gates are running before the PR update. [Fresh CLI probe](review/synced-cli-probe-3befa5bfb.log)

Both local release gates passed on `c92407b0a`, including 30 smoke tests and zero discrepancies among 393 core command backings. Merged the two changes outside the cancellation owners from `rust` `8fd3a9191` under Q05.5. [PR #3050](https://github.com/bitwisecook/tcl-lsp/pull/3050) now publishes `d8dee85fc`. The [nested inline review thread](https://github.com/bitwisecook/tcl-lsp/pull/3050#discussion_r4951483979) is resolved. [Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49878398055) [Review](https://github.com/bitwisecook/tcl-lsp/pull/3050#issuecomment-7782195911) [Local gates](review/gates-c92407b0a.txt)

The fully refreshed owner suites on published head `d8dee85fc` passed 3,493 registry, command-core and TclVM tests across 97 targets and 1,039 standalone tests across 30 targets. Both WASM coroutine executions, the five-release shell parity harness and the native Tcl library startup cases passed. Exact-head code review finished without findings. [Owner results](review/owner-suites-d8dee85fc.txt) [Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49878398055)

## Merged verification

PR #3050 merged at `c9321c73125877939019e153060263adb752260f` after all eight required checks and clean exact-head review. Fresh merged TclVM and standalone builds matched all 24 original supported-release comparisons, all 60 nested cancellation review comparisons and all ten interpreter-tree event comparisons. Both products preserve the Tcl 8.4 and 8.5 refusals with their existing option lists. The fresh CLI reported zero diagnostics. [Merged replay](notes/3027/merged/README.md) [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3027#issuecomment-7784182026).
