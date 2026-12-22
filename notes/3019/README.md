# #3019 subcommand completion in nested executable positions (C93, C99)

[PR 3234](https://github.com/bitwisecook/tcl-lsp/pull/3234), head `da04cf3c0`, base `1f5eb3ea6`. Not merged: held until after 2.2.8.

- **Baseline:** on a fresh `1f5eb3ea6` build all four recorded C93 residuals reproduce, as do unfinished array indices and braced `if`, `while` and `expr` conditions. The six new end-to-end tests fail there.
- **Candidate:** [replay.py](replay.py) ran fresh gate-built binaries through `tcl_probe.py --require-fresh`. All 98 cases pass ([rows](candidate-da04cf3c0.tsv)): the 78 recorded #2733 cases with unchanged CLI and settled LSP diagnostics, and the four C93 residuals on Tcl 8.4–9.1.
- **Wider positions:** [260 further rows](positions-816016216.txt) were read after the first publication, not settled. 19 are marked BAD. They are the limits below, not regressions.
- **Gates:** the six affected crate suites, `make rust-check` and `make prep-pr` pass.
- **Review:** an independent review of `00bf0a930` found four completion defects. Three are fixed with regressions. The fourth is the computed-rebinding limit below. The fixes themselves have not had a second review.

## Known limits

- A computed rebinding such as `$r string s2` is not seen inside `apply` and `uplevel` bodies.
- A file with `uplevel $script` or a bracketed `apply` still loses completion at its top level.
- `eval {…}` bodies, an unfinished index inside an expression, and a procedure defined inside a method are not covered.
- `coroutine NAME` and `interp create NAME` are not recorded as creating a command, so the builtin they shadow is still trusted. This belongs to the command identity owner (chunk 01).
