# #2998 upstream suite replay

The [154 suite records](results.jsonl) cover 11 stems, seven pinned C Tcl trees and both the C reference and TclVM built from `32922c361806df1cb37cd803d4726a3040ca3a06`. See [pass/skip/fail totals by release](totals.tsv). The VM runner uses the repository's `run_test` example, with only a release selector added to its argument-free startup. Each suite ran in a separate scratch directory under `LC_ALL=C.UTF-8` with a 45-second per-suite bound and unrestricted allocator behavior below a 3 GiB virtual-memory cap. No-summary outcomes and timeouts are recorded separately.

The native baselines use the exact corresponding source libraries. TclVM uses the manifest's current library for the historical 9.0.4 and 9.1b0 test sources, since the initialized Tcl interpreter exposes the current patchlevel. The backend overlay retains the repository's exclusions, with `lsearch -exact` membership in the Tcl 8.4-compatible copy.

C29 `init.test` now reaches 33 passes and three failures on Tcl 9.0.5. `tcltest.test` still stops at `file attributes` on 8.4, 8.6 and 9.0, and at `chan` in the 8.5 run. Both Tcl 9.1 test trees stop during library initialization because `tcl::InitAutoPath` is unavailable. These are separate startup or command-dispatch controls to reproduce before making a change.

C30 on 9.0.5, the remaining failed test counts are 49 in `binary`, 10 in `env`, 10 in `utf`, four in `util`, three in `tm` and nine in `autoMkindex`. `pkgMkIndex` hits the initial time bound. The JSON includes IDs reported by the harness. Some harness stress tests emit nested summaries, so the totals use the last `Total` line exactly as the production sweeper does.

C28 also reproduces here. On 9.0.5, `encoding.test` stops at `iso2022-jp` and `utfext.test` stops at the `encoding profiles` subcommand. The corresponding C suites reach summaries. The C183 channel ingress controls are independent of these blockers. [Encoding replay](../../2997/chunk-12/README.md)

To repeat the [sweep](sweep.py), build the existing `tcl-vm --example run_test` in a scratch checkout with its fixed `TclVersion::V9_0` startup replaced by `TclVersion::from_version_string` on `TCL_SWEEP_RUNTIME_VERSION`, defaulting to `V9_0`. Select its dialect with `release.dialect_profile_name()` and pass the same release to `vm.set_runtime_version`. From the product root, run `python3 sweep.py <pinned-toolchain-tmp> <release-aware-run_test>` with the manifest executables and source trees already built. The script prints JSON and leaves raw outputs in `tmp/2998-release-replay/`.
