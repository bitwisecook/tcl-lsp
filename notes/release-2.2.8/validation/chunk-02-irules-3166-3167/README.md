# iRules merged replays (#3166, #3167)

`replay.py ISSUE REPO CLI SERVER OUT.json` runs the issue's files in `fixtures/` through the fresh CLI (`diag` and `opt`) and the settled LSP, probed with `tcl_probe.py --require-fresh`. tclsh has no iRules events, so there is no native column.

| Fixtures | Expected |
| --- | --- |
| `3166-flow-*`: an earlier event sets what a later one reads | no W210, and the `set` stays |
| `3166-unset-*`: no event sets it | W210 |
| `3166-unread-*`: no event reads the earlier `set` | O126 removes it (`dict` and `elem` were always kept) |
| `3166-returned-static`: `return {$static::counter}` | no IRULE4005 |
| `3167-called-*`: the proc is called from a word an event evaluates | the proc stays |
| `3167-uncalled-*`: the proc is only named in text | O124 comments it out |

## Results

- #3166: merge `f93ef5f4b8` (PR 3298), clean `ci`-profile build in its own worktree. `merged-3166-f93ef5f4b8.json` and `.txt`: 73 rows, none bad, CLI equal to LSP.
- #3167: merge `e463209475` (PR 3342), clean `ci`-profile build in its own worktree. `merged-3167-e463209475.json`: 25 rows, none bad. `merged-3166-e463209475.json`: the 73 #3166 rows again, none bad.
