# #2940 interpreter profile inheritance

The [release control](repros/child-release.tcl) compares release globals, package version, numeral grammar, `namespace path`, trace subcommand availability and `lseq` across root, child, grandchild and root after deletion. Native Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all preserve their results in each interpreter. TclVM built during the #2938 merge verification agrees. The issue worktree is based on `e3cdf459a` and still needs its own fresh product replay.

Worker and pool entry points already install `Vm::inherit_pin` through the shared worker builder. Child setup still copies the release, command surface and pin separately. The runtime profile seam is also open. `DocumentEnvironment` currently uses the Tk identity for compilation, while both runtimes separately select the Tcl 8.6 subcommand gates. Preserve the existing native controls and test the worker's inherited package floors and overlay, the Tk module identity, and host command surface overrides in the runtime suites.

C175 remains in the performance queue. Its evidence concerns the specialisation a unit can use when the child or worker has no inherited pack facts.
