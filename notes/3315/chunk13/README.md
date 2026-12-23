# #3315, #3318, #3319 and #3320: words and 8.4 compilation in TclVM

[PR #3365](https://github.com/bitwisecook/tcl-lsp/pull/3365), head `45a32f6fa`, merged as `22d509d7b`. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/51411818465) passed on the head, and its exact-head review has no finding.

## Merged `22d509d7b`

A build of the merge in an empty target directory: `cargo build -p tcl-vm-cli --bin tclvm` and `cargo build -p tcl-cli --bin tcl`, both with `opt-level=1`. The `tclvm` hash is in [binary-sha256.txt](merged-22d509d7b/binary-sha256.txt).

| Set | Runs on 8.4, 8.5, 8.6, 9.0 and 9.1 | Match |
|---|---|---|
| [Every program in the four issues](merged-22d509d7b/issue-programs.txt) | 55 | 55 |
| [Matrix](matrix) of words, `catch`, `break` and `return` | 600 | 511 |

The 89 other rows ([list](merged-22d509d7b/matrix.txt)) are #3316 and #3317, which this PR does not change. The branch for them matches all 600.

`replay.py VM OUT ISSUE…` takes the programs from the issues and compares stdout and exit status with the pinned tclsh of each release.

`fresh-*.json` are `tcl_probe.py diag --require-fresh --oracle` runs of the first program of each issue on five dialects. `tcl opt` keeps the behaviour of all four on 8.4, 8.6 and 9.0.
