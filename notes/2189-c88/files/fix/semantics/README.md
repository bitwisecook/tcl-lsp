# C102 package files: C Tcl semantics

Read from pinned Tcl 9.0.5 `generic/tclPkg.c`, `tclCmdMZ.c`, `tclIOUtil.c` and
`tclInterp.c`, then confirmed with pinned tclsh 9.0.5 and 9.1.0 (probes/).

- `package ifneeded` stores the current `iPtr->scriptFile` (`info script`,
  including a setter override) as the loader's index file, or none.
  Re-registering a version replaces it.
- Selecting a loader pushes its package name on a names stack. The index
  file is recorded first, then the script runs. `SelectPackageFinal` pops
  the stack on every completion.
- `TclNREvalFile` (`source`) records the path, verbatim as given, for the
  top name after the channel opens. That is before decoding, so an unknown
  `-encoding` still records the file, while a missing file does not. Duplicates
  append. Nothing is recorded outside a loader. tclsh's main file uses
  `Tcl_FSEvalFileEx` and is not recorded.
- `source -nopkg` hides the stack only while `TclNREvalFile` opens the file.
  Because evaluation is NR-deferred, the stack is restored before the body
  runs. Files sourced inside are still recorded (`again.tcl` under nopkgPkg).
- Records persist across loader errors, and a retry appends again.
- `package forget` deletes the record, but the names stack is untouched. A
  loader that forgets itself still records files it sources afterwards (`sf`
  reports only `again.tcl`).
- `package files` arity is exactly one package (`TCL WRONGARGS`). It returns
  the stored list or empty.
- Observation outside this slice: during interpreter init C pushes `tcl`.
  `package files tcl` is `init.tcl` on 9.0.5 and empty on 9.1.0, which
  depends on library boot.

The TclVM circular-dependency guard (`package_loading`) is removed by forget,
so it cannot serve as C's names stack. A separate owner stack is needed.

baseline/: rust+C101 binaries. TclVM answers `{}` for every package.
Standalone reports `files` unsupported. All other witness rows already match C.
