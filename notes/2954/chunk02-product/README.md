# Chunk 02 product replay for #2954

The [C213 CLI candidate table](c213-d7dc207-cli.tsv) records all 85 case/profile pairs on `d7dc207`. The probe required a fresh binary, included suppressed diagnostics and selected W210. The candidate reports a read on every failing reference pair, including the missing element in Tcl 8.4 and both order and frame controls. It is quiet on every successful [native reference pair](../../release-2.2.8/c213/tcl-results.json).

Both tables are pre-merge evidence.

Fresh paired probes on the exact `4490826` product report W210 on the
explicit `$absent` in the [rebound `incr` control](../chunk02-native/supplemental/C220/rebound-explicit-read.tcl).
The Tcl 8.6 CLI starts at 2:6 and settled LSP covers 1:5–1:12 (zero-based).
There are no suppressed W210 rows. Both surfaces also report the existing
W212 on the same operand, a separate diagnostic.

The destructive-read control `unset missing [set witness target]` retains
W213 on `missing` at CLI 1:7 in a fresh Tcl 8.6 probe. Two existing additional
W213 rows are also present. The 56-fixture synced replay is in progress.


## Candidate replay

[The 4490826 result](candidate-4490826/summary.md) contains the fixture matrix and binary hashes. The explicit-target fixture and W213 evidence above are part of the same candidate.

Replay the 56 product-active fixture files from the native archive. The replay verifies the archived SHA-256 for each input and preserves its bytes in a dedicated one-file LSP workspace. The excluded files are the two C39 native oracle drivers and the two C198 native invocation drivers. C39 is inspected without the external `foo` definition, as in the original product report. Input metadata comes from `notes/2954/chunk02-native/fixture-provenance.tsv`.

Use built, fresh product binaries and Python 3.11+. The runner accepts a product worktree and an audit root. It never builds. Every product invocation uses the worktree’s Tcl probe with `--require-fresh --json`, `--show-suppressed` for CLI and `--settle` for LSP. It checks executable identity and checkout HEAD across the run.

```sh
python3 replay.py --audit-root /path/to/audit --worktree /path/to/product \
  --output-dir /path/to/new-receipts --expect-head 4490826 --lsp-dialect tcl8.6
python3 summarise.py /path/to/new-receipts > /path/to/new-receipts/summary.md
```

The default is one CLI file per invocation. Use repeatable `--batch-cli C213` style flags to replicate a CLI comparison across multiple fixtures from one finding. LSP always opens each fixture alone. Set `--target-dir` if the fresh executables live outside the worktree’s `target` directory. Repeat `--dialect`, `--finding` or `--case C213/x4.tcl` to select inputs. Use `--lsp-dialect` to keep settled LSP checks to a subset of the CLI profiles. Use `--manifest-only` to verify fixture bytes without running either binary. After an interruption, `--resume` reuses successful receipts for the same checkout and executable paths and modification times.

CLI positions are 1-based and LSP positions 0-based. Both use UTF-16 columns. The TSV compares W210 names and source anchors where there is an explicit expected coordinate. It also checks W211 on the `a(x)` store in C33 and the stores the C198 optimiser witnesses actually use. The original C39 `c6` control can reach its `unset` branch, so W210 is expected even though its default native invocation skips that branch. The replay writes raw receipts with all diagnostics and CLI suppression metadata. The archive retains the compact matrix.
