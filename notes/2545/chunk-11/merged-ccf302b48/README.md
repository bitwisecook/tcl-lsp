# #3218 on merged `rust`

Merge `ccf302b4859fba6281be98b86c87d04e4480dc10`, tree `cc11b59fe57d33aae1d76903292d522658c6554b`, equal to the tested head `8dc6a74df79870bde8b38898a4b2f53902517e4e`. Both products were built after deleting the target directories. `products.sha256` names them.

Exact CI passed every job on that head and Codex reported no findings. On `79dd94667` `make rust-check` and `make prep-pr` passed, TclVM and the command core passed 2,106 tests, and standalone passed 1,064. The later `rust` sync (#3246) brought in four disjoint files with the patch unchanged (Q05.5).

`replay.sh CHECKOUT OUT` compares with the five manifest pins, from a file and from stdin. The archived 8.6.16, 9.0.4 and 9.1b0 builds were not available here.

| Control | Runtimes | Rows that match |
| --- | --- | --- |
| Array ensemble: members, ambiguous prefix, compiled `array for`, `array default` | both | 10/10 |
| Procedure local order (C181) | TclVM | 10/10 |
| Tcl 9 default storage | TclVM | 4/4 |
| Indexed write through a promoted element alias (A00.76) | TclVM | 4/4 |
| Linked cells (#3013) | both | 10/10 |
| Dict ensemble arity (C241) | both | 10/10 |
| Array argument-count wording | both | 0/10, equal to the recorded residual |

[`with-3216/`](with-3216/) repeats the #3216 controls on this build. Every row equals the replay of merge `c9e1e0db9`.

`cli.json` is the fresh `tcl diag` probe over five dialects. `lsp.json` is the fresh settled server probe. It reports W002 for `array for` in the default 8.6 profile and W210 for `pair`, which that loop sets. The first server probe did not settle within 15 seconds while all the replays ran beside it. Run alone it settled, so the saved result is the second run.

## Open on #2545

- Standalone default storage and traces, including the promoted-element inventory and scalar writes (C184).
- Qualified and compiled `array` argument-count wording in both runtimes.
- The `array set` message through an undefined element alias, [recorded on the issue](https://github.com/bitwisecook/tcl-lsp/issues/2545#issuecomment-7969119275).
- The bytecode parity rows that other chunks listed there.
