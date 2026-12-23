# #3281: a command that reads and writes one variable

[PR #3300](https://github.com/bitwisecook/tcl-lsp/pull/3300), merged as `d359562a5`. SSA records a name that a command both substitutes and defines as a read of the version before it (`ssa.rs`, `uses_in_call` and `uses_in_barrier`).

## Candidate `c33207366`

`make rust-check` and `make prep-pr` passed. tcl-compiler and tcl-lsp-core: 14,634 passed, 0 failed. CLI tests: 171 passed. Corpus of 916 files against `rust` `69c12becb`: 3 differ, all correct (`bibtex.tcl` loses a false W220; `html.tcl` and `websocket.tcl` gain O127 inlines).

## Merged `d359562a5`

Clean `cargo build --locked --profile ci -p tcl-cli` ([rows](merged-d359562a5/replay.tsv)). Replay script: [replay.py](../../3230/chunk03/replay.py).

| Set | Programs | Match |
|---|---|---|
| `q` | calls that read and write one variable | 390 of 390 |
| `qe` | writes in embedded `[…]` | 170 of 170 |
| `qo` | evaluation order | 180 of 180 |
| `qb` | commands kept opaque | 220 of 220 |
| `h`, `k`, `l` | #3087, #3244, #3235 | 270, 600 and 410, all match |
| `both` | #3230 and #3229 | 1,622 of 1,630 (1,554 on `c70ddb11b`) |

`fresh-*.json` are `tcl_probe.py --require-fresh` runs on five dialects.
