# TclOO programs

Small programs that show how a build treats TclOO, compared with `tclsh`.

| Directory | Contents |
| --- | --- |
| `programs/valid` | Programs that run without a fault on Tcl 8.6 and 9.0 |
| `programs/valid-9.0` | The same, for features that only 9.0 has |
| `programs/faulty`, `programs/faulty-9.0` | Programs with a mistake, mostly ones that `tclsh` stops on |
| `baseline.json` | What `tclsh` printed, and what tcl-lsp did at `0d55e511b5` |

Run it from anywhere. It needs `tclsh8.6` and `tclsh9.0` on `PATH`, and takes
about 10 minutes on four free cores. Without `--server` the renames are skipped. `--only TEXT` checks the programs
whose path has that text.

```bash
python3 tests/tcloo/check.py --tcl target/ci/tcl --server target/ci/tcl-lsp-server
```

It checks four things:

- **Reports:** a valid program should get none, a faulty one should get one.
- **Transforms:** `opt`, `minify` (plain, `--compact`, `--aggressive`) and
  `format` must not change what a valid program prints.
- **Renames:** every class, method and variable of a valid program is renamed,
  and the program must still print the same. A refused rename is fine.
- **tclsh:** its answers must match the recorded ones, or the versions differ.

The baseline holds the known faults, so it is not a list of right answers. The
command prints `BETTER` or `WORSE` for each difference and exits with 1 if
anything is worse. Read each `WORSE` line: a changed message text counts as one.
After an intended change, record the new state with `--write`.

Two kinds of recorded rename fault come from the check itself: names such as
`args` and `unknown`, which Tcl treats specially, and method names that a
program builds from strings.
