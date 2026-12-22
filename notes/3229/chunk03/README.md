# #3229: forwarding a literal into a renamed or computed `incr`

[PR #3241](https://github.com/bitwisecook/tcl-lsp/pull/3241) keeps a direct call's head, name or amount as written when the edit could make Tcl compile the call as a native increment, which overflows differently on 8.4 and 9.x. Earlier evidence: [triage](../../3222/chunk-03-direct-triage) and [candidate](../../3222/chunk-03-direct-candidate).

`repros/` holds the overflow programs: computed, renamed, aliased, namespaced, quoted and expanded heads, with amounts 0, 1, -1, 127 and 128, at both 64-bit limits and at 2^31-1. The replay also runs the programs in [../../3230/chunk03/repros](../../3230/chunk03/repros), 163 in all, with [replay.py](../../3230/chunk03/replay.py).

## Candidate `ede21f81f`

`make rust-check` and `make prep-pr` passed. An earlier `prep-pr` run on this head stopped when the local disk filled up. tcl-compiler and tcl-lsp-core: 14,632 passed, 0 failed. `value_transfers_cli_opt`: 73 passed. [Corpus](corpus.txt): 916 files, diagnostics and rewrites identical to `rust` `1f5eb3ea6`; run on the candidate before it was merged with the #3230 fix.

## Merged `96d9e2729`

A clean `cargo build --locked --profile ci -p tcl-cli` in a new worktree of the merge: [1,520 of 1,630 rows](merged-96d9e2729/replay.tsv) match, the same rows as the candidate, against 974 on `1f5eb3ea6`; none worse. The rest are #3235 to #3240. The fresh probes on all five dialects are beside it. [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3229#issuecomment-7968486748).
