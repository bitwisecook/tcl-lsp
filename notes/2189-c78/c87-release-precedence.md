# Discovery order differs across Tcl releases

Both portable runtimes were built fresh for C78. They use the production native CLI and standalone `run_script` entry point to run `unknown-direct-provide-controls.tcl`. The files `c87-controls-{C,VM,native}-RELEASE.{stdout,stderr,status}` record all five release comparisons. Each invocation exits zero and has empty stderr because the Tcl script uses `catch` to expose command results.

C Tcl 8.4.20 and 8.5.19 preserve the `no` marker when a successful unknown callback both directly provides the requested version and registers an ifneeded loader. C Tcl 8.6.18, 9.0.4 and 9.1.0 execute the eligible loader and report `yes`. All five return the direct version when no loader matches and report a version conflict when the direct version does not satisfy the request. The fresh standalone runtime misses both direct cases on all five releases and also runs the legacy loader. The fresh native CLI passes the legacy matrix but skips the eligible modern loader.

The standalone-only draft needs this measured cross-runtime ordering split before it can be applied. Loader validation when the selected version differs from the direct version is a separate guarded behavior. The proposed correction should preserve loader selection, normal no-callback calls and callback error propagation.
