# #3332, #3353, #3376, #3377, #3378, #3379, #3387 and #3481: words with substitutions in TclVM

[PR #3448](https://github.com/bitwisecook/tcl-lsp/pull/3448), head `a1ca32aac8`, merged as `226836875`. CI passed on the head, and its review has no finding.

## Merged `226836875`

A build of the merge in an empty target directory: `cargo build -p tcl-vm-cli -p tcl-cli` with `opt-level=1`. Hashes are in [binary-sha256.txt](merged-226836875/binary-sha256.txt).

| Set | Runs on 8.4, 8.5, 8.6, 9.0 and 9.1 | Match |
|---|---|---|
| [Every program in the eight issues](merged-226836875/issue-programs.txt) | 40 | 40 |
| [Matrix](../../3439/chunk13/stopped-2026-12-24/cases) of words, `catch`, `break` and `return` | 600 | 600 |

`tcl opt --profile full` keeps the output of the eight programs on all five releases.

Programs and runs come from [replay.py and run.py](../../3439/chunk13/stopped-2026-12-24).
