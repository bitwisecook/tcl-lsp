# C101 standalone package forget: fix receipts

Product base: `rust` c4a93f80. Branch `claude/package-forget-2189-c101`.
Pinned C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 via `make ensure-tcl-deps`.
Standalone built with `TCL_TOMMATH_DIR` set to the pinned 9.0.5 libtommath.

`compare.py` runs each fixture under tclsh, `tclvm --tcl-version` and
`run_script --quiet --tcl-version`, and compares exit status, stdout and stderr.
Every Tcl result is printed by the fixtures as `catch` code, result and errorCode.

- `baseline/`: fresh build of c4a93f80. Standalone mismatches on every fixture and
  release. It rejects `forget` at every spelling, and `pre` resolves to `present`
  on 8.5+ because `prefer` is missing from its table.
- `green/`: after the fix. Standalone matches all four fixtures on all five
  releases. TclVM matches `forget`, `options` and the shared fixture. Its archived
  `loader.tcl` output is byte-identical to the baseline. It differs from C only in
  the `package versions` columns, where TclVM lists a provided-only version. That
  is the existing C79 defect and is unaffected by this change.
- `c101-red-standalone.log`: the test-first run of
  `package_forget_matches_pinned_tcl_releases` before the fix (bad option "forget").
- `c101-red-vm.log`: the same fixture passes on TclVM before the fix, which
  makes it a valid native control.
- `fixtures/expected/`: committed pinned-tclsh outputs used by both crate tests.
