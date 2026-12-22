# #3216 on merged `rust`

Merge `c9e1e0db91dddc65ece7fb8e277042c3ca1c4dcb`, tree `70fb0a3d2781de6b3812db7b83747b59f3020ffc`, equal to the tested head `2f56d3a7b41cb8615a3fe0a5bef84467de25510e`. Both products were built after deleting the target directories. `products.sha256` names them.

On that tree, exact CI passed every job and Codex reported no findings. TclVM passed 1,881 tests and standalone 1,062. `make rust-check`, `make prep-pr` and the no-libtommath suite (894) passed on `bb4f87215`. Its patch is identical, and the later `rust` sync brought in six disjoint files (Q05.5).

`replay.sh CHECKOUT OUT` compares both runtimes with the five manifest pins. The archived 8.6.16, 9.0.4 and 9.1b0 builds were not available here.

| Control | Rows that match |
| --- | --- |
| Literal uplevel frames | 12/12 |
| Broad source, frame and unknown controls ([by entry](by-entry.txt)) | 142/145 |
| TclOO methods, lifecycle names, aliased definition, linked cells, dict | 10/10 each |
| Original C171 witnesses | 17/20 |
| Original C97 override, boundary and stream witnesses | 10/10 each |
| Original C97 error witness (`bad.tcl`) | 5/10 |
| Aliased definition prefixes | 8/10 |
| Tailcall callers | 2/10 |
| Coroutine source | 5/10 |

The differences in the first six rows do not concern the entry under test:

- The three broad rows (C107, file mode) and the five `bad.tcl` file rows differ only in stderr. The standalone `run_script` example prints `error: MESSAGE` for an uncaught error and C prints the stack. Stdout and status match.
- `abs_unknown.tcl` on 8.4 stops at `namespace unknown`, which 8.4 lacks. TclVM words that error `unknown or ambiguous subcommand` and C words it `bad option`. The handler selection rows match from 8.5. `unknown_level0.tcl` on 8.4 has one `run_script` stderr row.

TclVM matches all ten rows of each of the last three controls. The standalone differences are the C106 ones listed in [`../correction-83240ab75/README.md`](../correction-83240ab75/README.md) and on #3008, plus the 8.4 and 8.5 prefix rows, which have no TclOO.

`cli.json` is the fresh `tcl diag` probe of the five new frame fixtures over five dialects. `lsp.json` is the fresh settled server probe, with no diagnostics.
