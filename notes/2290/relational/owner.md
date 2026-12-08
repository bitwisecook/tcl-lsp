# Undefined reads in Tclmeasure

The exact historical Tclmeasure source at d1b9c601 has archived W210 results at line 364 on `data` and line 501 on `type`. The existing simplified guard does not establish that these are fixed. A new source-matched CLI and LSP replay of that source is pending.

The first read depends on a stored predicate. `vectors` is set from `![info exists data]`, and the corresponding true branch writes `data`. The other path has a pre-existing value. A useful proof must follow the reaching definition of `vectors` and discard the relationship when either side can change. The second read depends on the exhaustive inner chain under the same outer disjunction. A proof can use comparable predicates and branch edges from the existing shared CFG and SCCP. W210 should consume the facts without parsing the conditions again or tracking arbitrary Boolean formulae per variable.

All five pinned C Tcl releases match the new reduced fixture, including both modes of the first case, all four modes of the second, and four true undefined reads after flag overwrite, unset, an omitted branch, or an unrelated condition. The transcript records the reduced controls. The exact source depends on real argparse and the Tclmeasure extension, and the reduced transcript does not substitute for verification of the full report.

## Existing shared proof and remaining boundary

The 2.2.6 commit 2374373eca added reachable negative variants to the internal test `existence_tests_cover_initialisation_paths_2290`. The fixture has no argparse, FromTo, or computed C command. The existing shared SCCP functions `stored_existence_predicate` and `last_remaining_existence_test` came from 3db291fbc1. Current source still carries both. The full-source structure has the expected stored predicate and branch shapes, with additional opaque caller-frame effects for FromTo and nested evaluation markers for the computed return command.

A safe correction needs proof of caller-frame target and effects for FromTo's constructed `uplevel` script and position-aware handling of embedded argument execution. Removing the barriers or exempting a name would also exempt genuinely unsafe paths. Continue with fresh product probes, then keep the issue open if the remaining proof would require a broad change. [Original backport](https://github.com/bitwisecook/tcl-lsp/pull/2561)
