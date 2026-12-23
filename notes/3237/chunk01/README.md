# #3237, #3239, #3236, #3238 (C358, C360, C357, C359): chunk 01

One cause: the CFG builder asks the registry about the command as written,
not about the builtin a rename or alias makes it reach.

`programs/` holds 142 programs; `replay.py BIN OUT.json programs --tcl
8.4,8.5,8.6,9.0,9.1 --generic` runs each beside its `tcl opt` rewrite and
compares stdout, stderr and exit status under the pinned Tcl releases.

Baseline on a fresh build of `rust` `ccf302b48`: 704 of 1,420 rows match
(142 programs, five releases, two profiles). The rows of #3230, #3229 and
#3235 stand at 1,944 of 2,040.

## Merged `bbccd78c6`

[PR #3292](https://github.com/bitwisecook/tcl-lsp/pull/3292) merged with every CI job green, a clean review and no threads. `cargo build --profile ci -p tcl-cli` in a new worktree of the merge gave the [replay rows](merged-bbccd78c6/replay.tsv):

| Programs | Rows matching | Before |
|---|---|---|
| this issue group (142), five releases, two profiles | 1,400 of 1,420 | 704 |
| #3230, #3229 and #3235 (204) | 2,032 of 2,040 | 1,944 |
| #3235 (41) | 410 of 410 | |

No row is worse. The 20 left in the first set are `w-exprp` (#3089) and `s-set-is-list` (#3273). `replay.tsv` also holds 2,179 generated programs on Tcl 8.6, of which 2,076 match; the others include #3271 and #3272.

`issue-programs/` holds the programs of the four issues: every rewrite matches on all five releases (`3239.tcl` needs `lassign`, so Tcl 8.4 rejects it before and after). The `fresh-w210-*.json` probes use `--require-fresh`: a plain and a renamed getter of an unset variable each keep W210, an aliased `info exists` has none. Diagnostics and rewrites of 1,816 corpus outputs are the same as on the reviewed head.
