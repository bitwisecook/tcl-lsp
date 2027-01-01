# Paths on Windows and macOS

`check.py` runs the path, `glob`, `exec` and registry cases of `windows.tcl` or
`macos.tcl` in a `tclvm` built for the machine it runs on, and prints each
answer next to that of C Tcl 9.1.0.

```sh
python3 tests/native_paths/check.py target/release/tclvm --tcl-library tmp/tcl9.1.0/library
```

- `windows.tsv` and `macos.tsv` hold the answers of C Tcl 9.1.0. Those for
  Windows were taken in Wine 9, those for
  macOS on macOS 27.3 (arm64). To take them again on the machine itself, add
  `--tclsh PATH --save`.
- `known.tsv` names the differences that are left, with the reason.
- Without `--tcl-library` the cases of `auto_execok` are left out, because the
  procedure is in Tcl's library.
- `test_check.py` tests the comparison itself, with `pytest`.
