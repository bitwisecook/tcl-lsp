# C10 product baseline

Fresh CLI and settled LSP at `1b39ab5` report no W210 on either fixture for any of the five Tcl profiles. Native Tcl exits 1 at `return $msg` on line 18 for `a3` and exits 0 for `a0` on all five pins. The product baseline includes the disjoint tcltest candidate and precedes the loop-selected caller-effect change. [Product results](baseline-results.tsv) · [Binary provenance](baseline-provenance.json) · [Pinned native results](../chunk02-native/results.tsv)

The runner uses `tcl_probe.py --require-fresh` for both executables. Run it from the audit checkout with fresh product binaries already built:

```sh
python3 notes/2960/chunk02-product/replay.py --issue 2960 --audit . \
  --worktree /path/to/product --output /path/to/receipts
```

For alternate product paths, use `--bin-dir`. The runner also accepts `--issue 2658` for the C3 fixtures.


## Candidate at 2c6311c

Fresh CLI and settled LSP agree on all ten fixture/profile comparisons. Both surfaces point to the `$msg` read in `a3` on every profile. The CLI position is 18:12 and the zero-based LSP position is 17:11. The matching `a0` control stays clear. The final compiler caller-frame suite passed all 23 cases, and the settled LSP end-to-end case passed on the same implementation. [Candidate results](candidate-results.tsv) · [Binary provenance and input hashes](candidate-provenance.json)
