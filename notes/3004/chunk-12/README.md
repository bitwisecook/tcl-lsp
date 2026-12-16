# #3004 completion and expression replay

Fresh TclVM and standalone builds at `32922c361806df1cb37cd803d4726a3040ca3a06` ran against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0, using `LC_ALL=C.UTF-8`. The [56 product transcripts](baseline.jsonl) cover both findings.

C54 passes all 42 comparisons of the three [archived completion witnesses](../../2160/c54-completion). This includes caught substitutions under `set` and `list` and both caught and inline loop transfers. Both product launchers match native stdout, stderr and status on every release.

TclVM passes all seven comparisons of the [C159 expression witness](expr-result.tcl). Standalone preserves the original spelling of a lone operand where Tcl converts it to a number. For example, both direct and procedure forms keep `1e300` and `01` on every release. Native Tcl prints `1e+300` and `1`. From Tcl 8.5, the native scripts also print `Inf` and `0.0` for `1e400` and `1e-400`. Use the shared number-read owner at the expression-result boundary, with the nonnumeric and release-specific invalid-octal controls retained.

[Verification on #3004](https://github.com/bitwisecook/tcl-lsp/issues/3004#issuecomment-7774608443)
