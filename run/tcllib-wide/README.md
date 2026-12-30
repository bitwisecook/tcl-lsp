# tcllib-wide

`allw.py` reads only files that end in `.tcl`. This set has the other Tcl code of Tcllib: `.test` and `.testsuite` files, and scripts without the ending,
known by `#! ... tclsh`, `exec tclsh "$0"` or a `-*- tcl -*-` mark in the first eight lines. `files.txt` lists the 780 files, relative to the source.

```bash
python3 prepare.py ~/src/tcl-lsp-steward/tcllib-src /tmp/tcllib-wide      # copies them as NAME.tcl, which `tcl diag` needs
FILES=/tmp/tcllib-wide/files-wide BIN=~/src/tcl-lsp-steward/bin CACHE=/tmp/wide-cache python3 compare.py NEW OLD
```

A build takes about 5 minutes on two cores and is read only once, from then on from the cache. `J` sets the number of processes (4).
Delete the cache file when a build with the same name changes. Read every differing line.

7b2d43f20e against 9587b250c2: 31,819 and 31,852 reports, 35 lines differ, none a lost true warning.
