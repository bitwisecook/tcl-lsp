# #3017 namespace-variable rename before and after indexing (C193, C194)

[PR 3245](https://github.com/bitwisecook/tcl-lsp/pull/3245), head `a5df62fc4`, base `1f5eb3ea6`. Not merged: held until after 2.2.8.

`python3 cold-rename.py SERVER 25` renames straight after opening, on the recorded `notes/2259/g7/repros`. 25 runs per row. "Complete" means the edits or the refusal a settled server gives.

| Reproduction | From | Other file | Complete before | Complete after |
|---|---|---|---:|---:|
| decl-upvar0 | b.tcl | open | 13 | 25 |
| decl-upvar0 | b.tcl | on disk | 0 | 25 |
| decl-upvar0 | a.tcl | open | 25 | 25 |
| decl-upvar0 | a.tcl | on disk | 25 | 25 |
| narrowing-flap | b.tcl | open | 14 | 25 |
| narrowing-flap | b.tcl | on disk | 0 | 25 |
| narrowing-flap | a.tcl | open | 24 | 25 |
| narrowing-flap | a.tcl | on disk | 0 | 25 |

- **C193:** the false refusal did not occur in any of the 100 narrowing-flap runs on the base. What varied was the C194 race.
- **After an edit:** `edit-then-rename.py` edits a settled file and renames at once. An independent review found that the first version of the fix still missed new references and collisions here. The current version gives the settled answer in 3 of 3 runs.
- **Gates:** `make rust-check`, `make prep-pr` and the full server suite (2,640 tests) pass on `a5df62fc4`. The table and the edit runs were repeated on that commit.
- **Packs:** Codex found that the private index copy was read without the workspace packs, which lost references inside a class that a pack command defines. Fixed for edited files and for files under a `source`-site namespace; the second gap was already on `rust`. The regression fails 12 of 12 runs without the fix.
- **CI:** `41b41974e` failed on a race in that new test (136 of 192 loaded runs). `a5df62fc4` removes the race (0 of 192), and the rename retries a cancelled read.
- **Still open, outside this issue:** a reference inside a plain pack `-role Body` argument is missed, because the per-item analysis reads the registry without packs by design. The full walk finds it.
- **Still open, outside this issue:** renaming a procedure from its declaring file misses callers in files not scanned yet, in 15 of 15 cold runs. Method and class renames also read the shared index without this wait, but were not measured.
