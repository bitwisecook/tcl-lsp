# #3244 and #3087: reads and writes in nested substitutions

[PR #3277](https://github.com/bitwisecook/tcl-lsp/pull/3277). O109 counts a name inside `[…]` as a by-name read whatever quotes or braces surround it. O125 stops above a nested decision whose header writes the variable in a substitution, and keeps a store where a substitution writes a variable its value reads.

`repros/3244` holds 60 programs, `repros/3087` 27, and `repros/review` 3 with a quoted or braced target, which the first version of the PR broke and review caught. The replay script is [replay.py](../../3230/chunk03/replay.py).

## Candidate `def05a4ac`

`make rust-check` and `make prep-pr` passed. tcl-compiler and tcl-lsp-core: 14,634 passed, 0 failed. `value_transfers_cli_opt`: 77 passed. Corpus of 916 files against `rust` `2b439dc6f`: every rewrite identical; diagnostics differ only by the three false W210s #3242 removed.

## Merged `c70ddb11b`

A clean `cargo build --locked --profile ci -p tcl-cli` in a new worktree of the merge ([rows](merged-c70ddb11b/replay.tsv)). Before is `rust` `2b439dc6f`; no row is worse.

| Set | Programs | Before | After |
|---|---|---|---|
| `k` | #3244 | 310 of 600 | 600 of 600 |
| `g3` | #3244, first found | 20 of 90 | 90 of 90 |
| `h` | #3087 | 110 of 270 | 270 of 270 |
| `fx` | #3087's 214 validation fixtures | 2,140 of 2,140 | 2,140 of 2,140 |
| `cx` | quoted and braced targets | 30 of 30 | 30 of 30 |
| `l` | #3235 | 390 of 410 | 410 of 410 |
| `both` | #3230 and #3229 | 1,554 of 1,630 | 1,554 of 1,630 |

Fresh W210 probes on all five dialects are unchanged. Issue verification: [#3244](https://github.com/bitwisecook/tcl-lsp/issues/3244#issuecomment-7994481695), [#3087](https://github.com/bitwisecook/tcl-lsp/issues/3087#issuecomment-7994482050).

Still open: #3256 (O109 with O100 and O102 disabled) and #3162, whose own repro (O126) still fails; its two variants among #3235's programs now match.
