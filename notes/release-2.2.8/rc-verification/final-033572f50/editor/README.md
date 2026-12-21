# External RC editor, pack, completion and case-file replay

Run with Python 3.11 or later after the clean release build produces both binaries.

```sh
cd /workspace/steward-final-rc-replay/editor
curl -fsSL https://github.com/user-attachments/files/32460757/tcl-lsp-pack-roles-issue.md > 2181-report.md
python3 prepare.py
python3 replay.py
```

The groups can also run separately with `python3 replay.py completion 2288 editor pack`.
The runner uses the pinned Tcl wrappers for the archived #2288 case-file oracles.
It requires fresh release products and gives each LSP row its own workspace. It compares
the historical diagnostic positions, selected completion labels and details, lens
counts and reference ranges, semantic token roles, and code-action counts as applicable.
The reporter pack fixture text is extracted from `2181-report.md`. The pack replay
compares settled snapshots following open, edit, override, and reopen. Historical
transient diagnostic publications depend on startup and are outside the comparison.

Some exact source fixtures were not included in the previous audit. The preparation
script extracts published issue snippets and fetches the two pinned upstream #2287
sources, retaining the import-relocation controls. The editor runner records any
missing fixtures as unrun and keeps raw differences for reconstructed fixtures.

The latest exact receipt is counted by group in `*-results.json`. A row with
`unrun` has a concrete setup or fixture failure. A row with `matches: false`
ran and differed from the archived evidence.
