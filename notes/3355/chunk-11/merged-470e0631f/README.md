# #3355 replayed on merged `rust` `470e0631f`

PR #3424, merged on 2026-12-24. `tcl` was built from a new clone of `470e0631f` with an empty target directory (rustc 1.100.1, `cargo build --locked -p tcl-cli -p tcl-vm-cli`).

`ei.py` optimises 20 programs that read `errorCode` or `errorInfo` after an error with `tcl opt --profile full`, and runs each before and after in the pinned `tclsh`.

| Tcl | Programs | Wrong |
| --- | --- | --- |
| 8.4.20 | 20 | 0 |
| 8.5.19 | 20 | 0 |
| 8.6.18 | 20 | 0 |
| 9.0.5 | 20 | 0 |
| 9.1.0 | 20 | 0 |

Before the fix, 8 of the 20 were wrong on 8.4, 8.6 and 9.0.

Run it with `python3 ei.py BINARY 8.4,8.5,8.6,9.0,9.1`; `S` in the script is a directory with `bin/BINARY` and `pin/tclsh<release>`.
