# #3235: O125 sinks a store away from another read

[PR #3246](https://github.com/bitwisecook/tcl-lsp/pull/3246) lets O125 move a store only when every read in its def-use chain falls inside a target branch, at or after the place the store moves to. A registry check covers nested scripts and `switch -glob` or `-regexp`, whose reads the chains do not record.

`repros/` holds 41 programs: by-name reads in substitutions, in other arms and earlier in the target arm, in the script around the store and in the next loop iteration, with controls. The replay also runs the 163 programs of [#3230](../../3230/chunk03/repros) and [#3229](../../3229/chunk03/repros), with [replay.py](../../3230/chunk03/replay.py).

## Candidate `6cf014a71`

`make rust-check` and `make prep-pr` passed. tcl-compiler and tcl-lsp-core: 14,633 passed, 0 failed. `value_transfers_cli_opt`: 74 passed. [Corpus](corpus.txt): 916 files, diagnostics identical, five files rewritten differently; the sink dropped in each was wrong.

## Merged `2b439dc6f`

A clean `cargo build --locked --profile ci -p tcl-cli` in a new worktree of the merge ([rows](merged-2b439dc6f/replay.tsv)): 390 of 410 rows match for this issue (156 before) and 1,554 of 1,630 for the other two (1,520 before); none worse, rewrites identical to the candidate's. [tcllib check](merged-2b439dc6f/tcllib.txt) on 8.5 to 9.1: `orig` is unoptimised, `ci-m` is `rust` `96d9e2729` and `ci-m35` is the merge. The fresh W210 probes on all five dialects are unchanged. [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3235#issuecomment-7976962110).

The 20 rows left are `evalr.tcl` and `upvar.tcl`, where another pass deletes the store (#3162). #3244 (O109, a by-name read in a `switch` arm) was found here.
