# #2940 interpreter profile inheritance

The [release control](repros/child-release.tcl) compares release globals, package version, numeral grammar, `namespace path`, trace subcommand availability and `lseq` across root, child, grandchild and root after deletion. Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each preserve their results across the four snapshots. TclVM built during the #2938 merge verification agrees on the five matching patch levels. The issue worktree still needs its own fresh product replay.

Worker and pool entry points already install `Vm::inherit_pin` through the shared worker builder. Child setup still copies the release, command surface and pin separately. The runtime profile seam is also open. `DocumentEnvironment` currently uses the Tk identity for compilation, while both runtimes separately select the Tcl 8.6 subcommand gates. Preserve the existing native controls and test the worker's inherited package floors and overlay, the Tk module identity, and host command surface overrides in the runtime suites.

The worker test enables threads with Tcl 8.6, repins the parent to Tcl 9.0, and starts a worker. `thread::send` reports that the worker exited before replying. The worker installs the Tcl 9.0 pin captured when it was spawned, then applies the older command surface saved when threads were enabled. The incompatibility assertion fails. The extracted regression reproduced the failure with the same worker source in the integrated numeric build. The issue-worktree regression also covers the pool entry point and awaits its first Cargo run. [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/2940#issuecomment-7704738094)

The issue branch merged current `rust` into `448b5c76e` with the test-only worker changes preserved byte for byte. The runtime-profile test is staged separately for a fail-first Cargo run. The branch then merged the shared release gates at `0f302c4aa` and the namespace guard changes at `87481382e`. Both merges preserved the worker regression byte for byte.

Run `tclsh<release> notes/2940/repros/child-release.tcl` for each reference. All eight shells answer `can't find package Thread` to `package require Thread`. The worker repin uses `Vm::set_runtime_version` through the Rust embedding test, and the Tcl reference comparisons cover the child control.

C175 remains in the performance queue. Its evidence concerns the specialisation a unit can use when the child or worker has no inherited pack facts.

With the frame-reach PR in review, the dedicated worktree at `87481382e` started its fresh product baseline and fail-first checks. The shared Cargo workspace artifacts were cleared before switching worktrees.

Fresh CLI, settled LSP, TclVM and standalone builds at `87481382e` completed the child-release replay. All eight CLI/LSP diagnostic pairs agree. Both engines match the five references with their pinned patch levels. The extra Tcl 8.6.16, 9.0.4 and 9.1b0 comparisons report a different `package provide Tcl` value because the engine flags select the series' pinned build.

`cargo test --locked -p tcl-vm --test cmd_thread_e2e new_workers_inherit_the_current_command_surface_after_a_repin -- --nocapture` exited 101 on the issue worktree. The spawned worker hit `worker command surface must remain compatible with its dialect`, and the caller received `thread "2" exited before replying`.

The separate test-only `cargo test --locked -p tcl-registry --lib runtime_profiles_follow_the_environment_core` exited 101 with E0599. It covers the Tk, plain Tcl and iRules profile projections through the missing `DocumentEnvironment::runtime_profile` entry point.

The worker regression is committed as `eb6ab4549`. The candidate captures the current command surface with its pin when a child, thread or pool worker starts. Both runtimes use the environment's runtime profile at their shared ensemble gate.

The worker-repin regression passed with the candidate. Both the thread and the pool worker report Tcl 9.0, evaluate `0755` as `755` and return `1 2 3` from `lseq 1 3`. The runtime profile test and all four VM context controls passed. The context controls include the existing child, thread and pool tests for the parent's package floors and overlay.

Fresh `dbca03c80` products passed all eight CLI and settled LSP diagnostic pairs. TclVM and the standalone native runtime matched all five patch-level peers on the child-release fixture. Tcl 8.6.16, 9.0.4 and 9.1b0 matched every field except `package provide Tcl`, where the engine's series flag selects 8.6.18, 9.0.5 and 9.1.0 respectively. All 1,489 registry tests and 1,778 VM tests passed, including coroutine checks for both WASM entry points.

The branch merged the frame-reach changes from `rust` into `3a5eef699` without conflicts. The fresh interpreter replay passed on the integrated revision. All 1,489 registry and 1,778 VM tests passed there as well, including both WASM coroutine controls. `make rust-check` and `make prep-pr NPROC=4` passed and left a clean worktree. PR #3032 is open into `rust` on the tested commit. [PR #3032](https://github.com/bitwisecook/tcl-lsp/pull/3032)

Review finished on `3a5eef699a6e87a48596abe229ad577e21a08a95` with no findings or review threads. CI is running on the same head. [Review result](https://github.com/bitwisecook/tcl-lsp/pull/3032#issuecomment-7724546398)

PR #3032 merged to `rust` at `d74864b2628465e49beac34156530da2afa98439` after 32 passing CI checks and a clean review of `3a5eef699`. The merged worktree is detached at the exact commit. The fresh interpreter replay and worker regression checks are running.

Fresh `d74864b26` CLI and settled LSP agreed in all eight rows of the child and grandchild fixture. TclVM and the standalone engine matched each of the five exact Tcl patch levels in stdout, stderr and exit status. The three adjacent references matched after accounting for the patch reported by `package provide Tcl`. The comparison found no other differences.

`cargo test --locked -p tcl-vm --test cmd_thread_e2e` passed all 27 cases. The original failing worker test now passes for both `thread::create` and `tpool`. `cargo test --locked -p tcl-registry --lib runtime_profiles_follow_the_environment_core` passed its regression and `cargo test --locked -p tcl-vm --lib _context` passed all four controls. The controls cover the inherited child and worker contexts and keep the existing numeric boolean context check. The merged worktree is clean. S11 is verified and #2940 remains open for C175. [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2940#issuecomment-7725200755)
