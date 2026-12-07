# C87 legacy selection: one package-state borrow

## Recommendation

Refactor the attempt-1 legacy discovery into a helper operating on `&PackageState`, and have the caller hold `interp.packages.borrow()` once around both the provided-version probe and loader selection/script clone. The helper should return a small owned result (`Provided(version, satisfies)`, `Loader(version, script)`, or `Missing`); after the `Ref` is dropped, the caller can set the result/build the version-conflict error or evaluate the selected script. Callback completion remains checked before this helper, so callback `Error` and non-OK completion retain priority.

Factor current `best_ifneeded` into a `best_ifneeded_in(&PackageState, ...)` selector so this path reuses its exact version ranking and does not rescan the map. Prefer returning the selected script in the helper result: current standalone code scans `ifneeded` keys and then borrows/looks up the selected `(name, version)` again. This removes that second borrow and map lookup. Ordinary attempt-0 selection remains unchanged semantically; the helper can also serve it if returning the script there is desired.

The existing maps are separate (`PackageState.provided: BTreeMap<name, version>` and `ifneeded: BTreeMap<(name, version), script>` at `runtime/rust/src/cmd_package.rs:43-48`). Therefore the absent-provided legacy case necessarily performs the provided-map `.get(name)` plus the existing ifneeded candidate scan. It can share one `PackageState` borrow, but cannot literally reduce those to one BTree lookup without changing the storage/index shape or introducing a mutation-generation shortcut. The helper adds no full-map scan beyond `best_ifneeded`'s existing one. It removes one RefCell borrow and the second selected-script tree lookup.

## C87 control

The existing exact direct+loader case in `c87-test-first-corrected.patch` is the important precedence assertion: 8.4/8.5 must return `0 2.0 2.0 no`, modern releases `0 2.0 2.0 yes`. Pinned Tcl 9.0.5 stdout is saved at `c87-controls-C-9.0.5.stdout`; the `direct_and_load` row ends `yes`. The same control checks callback error priority and ordinary pre-registered loader behavior.

## C88 boundary exposed by C87

C87's modern order intentionally executes a newly registered loader even if the callback directly provided a conflicting version. I confirmed pinned Tcl 9.0.5 with `c87-conflict-loader-C.tcl`: it runs the loader marker and returns `attempt to provide package conflict_loader 2.0 failed: package conflict_loader 1.0 provided instead`, then `package provide conflict_loader` is empty. The current standalone after-loader code accepts only `Some(Ok(_))` and then falls through on `Some(Err(_))`, so this C87-reachable case would report unfound instead. That is the existing C88 loader-validation gap, but the C87 callback-created-loader path exposes it; keep it a separate fix only if C87 does not claim this case, otherwise add a focused regression and make the standalone completion preserve C's wrong-provide error/forget behavior.
