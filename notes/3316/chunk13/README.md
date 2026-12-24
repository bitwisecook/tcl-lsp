# #3316, #3317, #3331 and #3362: loop jumps, `return` and `dict` write-back in TclVM

[PR #3392](https://github.com/bitwisecook/tcl-lsp/pull/3392), head `6d18582b6`, merged as `78331b6bd`. CI passed on the head, and its exact-head review has no finding.

## Merged `78331b6bd`

A build of the merge in an empty target directory: `cargo build -p tcl-cli -p tcl-vm-cli -p tcl-lsp-server` with `opt-level=1`. Hashes are in [binary-sha256.txt](merged-78331b6bd/binary-sha256.txt).

| Set | Runs on 8.4, 8.5, 8.6, 9.0 and 9.1 | Match |
|---|---|---|
| [Every program in the four issues](merged-78331b6bd/issue-programs.txt) | 35 | 35 |
| [Matrix](../../3315/chunk13/matrix) of words, `catch`, `break` and `return` | 600 | 600 |

On the merge of PR #3365 the same matrix matched 511; the 89 others were #3316 and #3317.

`dict` came with 8.5. On 8.4 the programs of #3331 match because both sides report the unknown command.

Programs and runs come from [replay.py](../../3315/chunk13/replay.py). `fresh-*.txt` are `tcl_probe.py diag --require-fresh --oracle` runs of the first program of each issue. `tcl opt --profile full` keeps the behaviour of all four on 8.6 and 9.0.
