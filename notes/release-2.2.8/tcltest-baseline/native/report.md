# Native Tcl baseline for #2117, #2912, #2913, #2915 and #2959

All 75 script runs matched on the five pinned native Tcl versions. Each version ran 15 scripts, including 23 tcltest cases with 9 successful bodies and 14 expected errors, plus one standalone proc with an expected nonzero exit. `make ensure-tcl-deps` exited 0 after building every exact pin. [Replay commands](commands.md) · [Results and exit statuses](results-all.tsv)

| Tcl | tcltest | Script matches |
| --- | --- | ---: |
| 8.4.20 | 2.2.11 | 15/15 |
| 8.5.19 | 2.3.8 | 15/15 |
| 8.6.18 | 2.5.11 | 15/15 |
| 9.0.5 | 2.6.1 | 15/15 |
| 9.1.0 | 2.6.0 | 15/15 |

| Issue or control | Native outcome on every pin |
| --- | --- |
| #2117 originals | Imported and qualified pass. |
| #2117 early reads and missing control | Both early spellings fail on `err` before the `catch` substitution. The missing control fails on `missing`. |
| #2912 | The test fails on `absent` and exits 0. The proc control fails on `missing` and exits 1. |
| #2913 | The second test fails on `absent` with or without the first test. The first test passes when present. |
| #2915 | The fully qualified and imported tests both fail on `absent`. |
| #2959 ordering | Reading before the same-command substitution fails on `sameBefore`. Reading after the substitution passes. The skipped branch fails on `skipped`. A setup listed after the body option still binds `fromSetup` for the body. These outcomes hold in both command spellings. |
| #2959 nested setup and cleanup | An inner catch in setup binds `nestedResult` for the body. A cleanup-only write fails to seed the earlier read of `cleanupOnly`. These outcomes hold in both command spellings. |

The product manifest and installer came from `3cc1251deedde14edd4d6719ba40f47940fcc28e`. The fixture checkout was `f85cf3982131e53a80d2d27b1c74d7a322e7925a`. The installer built all five interpreters in isolated paths and fetched the missing Tcl 9.0.5 source from upstream tag `core-9-0-5`. The copied harness reproduced the results table byte for byte in a fresh output directory.

The replay sources the original audit fixtures and calls `cleanupTests` to record counts. It uses the audit wrapper for #2117 and runs the standalone #2912 proc directly. [Original baseline](../README.md) · [#2117 fixtures](../../../2117/fresh-check) · [Ordering controls](../../../2117/ordered-body/order-controls.test) · [Qualified ordering controls](order-controls-qualified.test) · [Imported nested setup controls](nested-setup-controls.test) · [Qualified nested setup controls](nested-setup-controls-qualified.test)
