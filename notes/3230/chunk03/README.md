# #3230: a renamed `incr` nested in a substitution

After `rename incr plus`, a nested `[plus n]` was not recorded as writing `n`. O102 forwarded the old value, and O109/O126 could delete the store. [PR #3233](https://github.com/bitwisecook/tcl-lsp/pull/3233) records the renamed read-modify-write in statement substitutions and in `if`/`elseif`/`while` conditions, and keeps O125 out of a function that substitutes a rebound command.

`repros/` holds 124 programs: the original #3230/#3229 fixtures, more forms of the same fault, O125 probes (`s-*`) and an independent reviewer's programs (`r-*`). `replay.py` runs each original and rewrite directly and through `source`, and compares stdout, stderr, exit status and result on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 under the matching and the generic profile.

```bash
python3 notes/3230/chunk03/replay.py "$TCL_BIN" "$PWD/notes/3230/chunk03/repros" out.jsonl
```

## Candidate `1e4b2cc69`

- [Replay](candidate-1e4b2cc69/replay.tsv): 1,132 of 1,240 rows match, against 656 on `rust` `1f5eb3ea6`. No row that matched before differs now. The replay used the `ci`-profile build of `3a2684397`; the later commits change documentation and inline one binding.
- The remaining 108 rows also differ on `rust`: #3229, #3235, #3236, #3237, #3238 and #3239.
- [Corpus](candidate-1e4b2cc69/corpus.txt), 916 files on `tcl8.6`: every diagnostic is identical. One rewrite differs. `math/special.tcl` imports commands, so O125 no longer sinks `m`; that sink had also been blocking two O119 packings.
- `tcl_probe.py diag --require-fresh --oracle` on all five dialects: the W210 controls are unchanged.
- tcl-compiler and tcl-lsp-core: 14,632 passed, 0 failed, 6 ignored. `value_transfers_cli_opt`: 71 passed. `make rust-check` and `make prep-pr` passed.

## Merged `8d48f5296`

[PR #3233](https://github.com/bitwisecook/tcl-lsp/pull/3233) merged after every CI job passed and exact review was clean, with no threads. A clean `cargo build --locked --profile ci -p tcl-cli` in a new worktree of the merge gave the [same 1,240 replay rows](merged-8d48f5296/replay.tsv) as the candidate. The fresh probes on all five dialects are beside it (`fresh-w-*` is the W210 control). [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3230#issuecomment-7967034724).
