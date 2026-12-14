# #2937 namespace event domains

The [#2292 fixtures](../2292/group12/witness/w) exercise command lookup through namespace creation and deletion, export, import, forget, and unknown handlers. The merged [#2851 tests](../2292/group12/README.md) check which runtime guard domains change. Both runtimes currently repeat the same three epoch updates at their namespace event boundaries.

The new `namespace_events_only_move_the_lookup_domains` regression failed to compile on `9e1c5040d` because the runtime API has no `NamespaceEvent` or `GuardManager::on_namespace_event`. With candidate `a15453ccb`, all ten tests in the shared guard module passed using `rustc --edition 2024 --test rust/tcl-runtime-api/src/guard.rs`. The regression issues tokens for each domain and checks the effect of every event type.

The candidate moves the three lookup updates into `GuardManager::on_namespace_event`. It labels the existing mutation sites in both runtimes and retains the timing of each update. The existing tests for scope, re-entrant lookup, and namespace lifecycle still need to run in both engines.

All 45 native reference runs are recorded from Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The five fixtures that use `namespace unknown` or `namespace ensemble` error on Tcl 8.4. Import and forget, namespace creation and deletion, and global unknown rebinding succeed on all five releases. The fresh issue-worktree CLI, settled LSP and engine comparisons are pending.
