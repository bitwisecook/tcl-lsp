# Replays of single issues and wider comparisons

Programs are taken from `$STEWARD/bin` (default `~/src/tcl-lsp-steward/bin`): `tcl-NAME`, `tclvm-NAME`, `run_script-NAME`, `lsp-NAME` and `tclsh8.4` to `tclsh9.1`. `NAME` is a build. Each script writes under `/tmp/steward-…`. Use a UTF-8 locale.

| Script | What it does |
|---|---|
| `i9.py NAME` | issues of pull request 9, runtimes and analyser. On 8.4 the standalone runtime keeps the named limit of #3728 |
| `ttests.py NEW OLD -v` | reports for Tcl's own test and library files of 8.4 to 9.1, one build against another. The sources are in `$STEWARD/tcl/src-8-4-20`, `src-8-5-19`, `src-8-6-19`, `src-9-0-5` and `src-9-1-0` |
| `d7.py NAME…` | issues of pull request 7, analyser and optimiser |
| `b7.py NEW OLD` | every Tcl example in the issues of pull request 7 (`b7.json`), both runtimes against tclsh |
| `sp7.py NAME…` | speed issues of pull request 7 |
| `i6.py`, `l6.py` | issues of pull request 6, analyser and language server. `i6.py` takes the program folder from `$BIN` |
| `g.py NAME` | `global` and `upvar` reads |

A build from before the repair must fail its issues, or the script proves nothing.
