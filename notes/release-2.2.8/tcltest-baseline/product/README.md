# Chunk 02 W210 product baseline

The fresh CLI and settled LSP agreed on the visible W210 names and start positions in all 100 comparisons. Each of the 20 fixtures gave the same result under Tcl 8.4, 8.5, 8.6, 9.0 and 9.1. The CLI had no suppressed W210 rows. [Baseline results](baseline.tsv) · [Fixture paths, hashes and expected reads](fixtures.tsv) · [Native Tcl replay](../native/report.md)

CLI positions are 1-based and LSP positions are 0-based. Columns count UTF-16 code units. The expected position is the start of the `$` read. In the native Tcl 8.4 run, the C9 fixtures that use `dict` fail during setup.

| Fixture | Expected read, 1-based | CLI W210, 1-based | Settled LSP W210, 0-based |
| --- | --- | --- | --- |
| 2117-imported | ∅ | ∅ | ∅ |
| 2117-qualified | ∅ | ∅ | ∅ |
| 2117-imported-early | err 8:23 | ∅ | ∅ |
| 2117-qualified-early | err 8:23 | ∅ | ∅ |
| 2117-missing | missing 9:53 | missing 4:1 | missing 3:0 |
| 2912-exact | absent 6:13 | absent 3:1 | absent 2:0 |
| 2912-proc | missing 1:20 | missing 1:20 | missing 0:19 |
| 2913-exact | absent 4:30 | ∅ | ∅ |
| 2913-first-removed | absent 3:30 | absent 3:1 | absent 2:0 |
| 2915-exact | absent 2:44 | ∅ | ∅ |
| 2915-imported | absent 3:33 | absent 3:1 | absent 2:0 |
| 2959-order-imported | sameBefore 5:10, skipped 14:10 | ∅ | ∅ |
| 2959-order-qualified | sameBefore 4:10, skipped 13:10 | ∅ | ∅ |
| 2959-nested-setup-imported | cleanupOnly 15:10 | ∅ | ∅ |
| 2959-nested-setup-qualified | cleanupOnly 14:10 | ∅ | ∅ |
| 2286-t9 | ∅ | ∅ | ∅ |
| 2286-m0 | ∅ | ∅ | ∅ |
| 2286-m1 | missing 6:44 | missing 3:1 | missing 2:0 |
| 2286-q0 | ∅ | ∅ | ∅ |
| 2286-v8 | ∅ | ∅ | ∅ |

The first #2912 check on Tcl 8.6 reported `$absent` at the `test` command head. The settled LSP range starts at line 2, column 0 and ends at line 8, column 12 (0-based). The actual read starts at line 6, column 13 (1-based). The five-profile matrix reproduced the start-position mismatch.

## Provenance

Product checkout `4325e11470dbb5f3850af0bff3479c266baced31` is a regression-test-only commit on `rust` `3cc1251deedde14edd4d6719ba40f47940fcc28e`. The tracked checkout was clean. The probe recorded `specs/upf.tclspec` as the newest source at `2026-12-16T17:12:45Z` and accepted both binaries as fresh. The first #2912 check used the baseline server at `2026-12-16T17:17:46Z`. The full matrix used the following binaries from the same source.

| Executable | Modification time (UTC) | SHA-256 |
| --- | --- | --- |
| `target/debug/tcl` | `2026-12-16T17:17:47Z` | `8e5a6a94f1dec06e5f7448de959de0e0ae24e15e3f1a245adb033eee6af964b5` |
| `target/debug/tcl-lsp-server` | `2026-12-16T17:20:31Z` | `d622f4ec64a6d34ccf9004c8313a9fb422bf7daf7f7768d19adab27c9fef3aa9` |

## Replay

Run from the audit checkout with Python 3.11+ and fresh debug binaries in the product checkout. The runner checks each archived fixture by SHA-256 and copies it into an isolated one-file workspace. It invokes the product checkout’s Tcl probe with `--require-fresh` on every command, using `--show-suppressed --code W210 --json` for the CLI and `--settle --json` for LSP. Results go to standard output as TSV. Binary and checkout provenance goes to standard error. [Replay script](replay.py)

```sh
python3 notes/release-2.2.8/tcltest-baseline/product/replay.py \
  --audit-root . --worktree /path/to/baseline --check-baseline > baseline-replay.tsv

python3 notes/release-2.2.8/tcltest-baseline/product/replay.py \
  --audit-root . --worktree /path/to/candidate > candidate-replay.tsv
```

Use repeatable `--case` and `--dialect` flags for a subset. For a build in a separate Cargo target directory, pass `--target-dir`. The default executable profile is `debug`. With `--check-baseline`, differences yield exit 1 and the TSV still contains the observed results. Probe and fixture failures yield exit 2.
