# Native reference checks for 2.2.8 at 033572f50

Run `python3 replay.py` from this directory. The replay reads pinned audit objects with git show, uses saved reporter files and runs every case in its own temporary directory. It requires the worktrees and native interpreter paths recorded in the script. The CLI and LSP product checks are separate.

All 417 current comparisons matched. No current rows went unrun. Each of the five Tcl releases ran 83 cases. Jim 0.84 ran the two Jim cases. The 16 older Jim comparisons remain in historical.json. At replay time the latest Jim release was 0.84, verified with `gh api repos/msteveb/jimtcl/releases/latest --jq .tag_name` and `gh api repos/msteveb/jimtcl/commits/0.84 --jq .sha`.

The matrix comprises 242 current rows from rc-verification/tcl-jim.json, 110 from 2733/merged-tcl-reference.json and 65 from 940/steward-fdeecbe76/native.json. See summary.json for the pinned revision, shell hashes and input table hashes. Each results.json row identifies a zero-based table index, source files, hashes, argument vector, expected fields and actual outputs.

Expected native errors count as matches when the archived outcomes agree. For #2117 the historical comparison uses exit status, failure headings and read errors. The runner additionally requires exactly one test, no skips, the matching pass or failure count and empty stderr. Both spellings pass on all five interpreters and the three negative controls fail as expected on each. For #2555 the runner also compares the output file in the default and explicit directories.

The reporter excerpts were inspected and saved using `python3 capture.py` before the run. Their origin and hashes are in reporters/sources.json. Replaying the saved files requires no network access. Refreshing them would read live issue text and should be reviewed separately.
