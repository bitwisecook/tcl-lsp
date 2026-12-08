# Undefined reads in Tclmeasure

The exact historical Tclmeasure source at d1b9c601 has archived W210 results at line 364 on `data` and line 501 on `type`. The existing simplified guard does not establish that these are fixed. A new source-matched CLI and LSP replay of that source is pending.

The first read depends on a stored predicate. `vectors` is set from `![info exists data]`, and the corresponding true branch writes `data`. The other path has a pre-existing value. A useful proof must follow the reaching definition of `vectors` and discard the relationship when either side can change. The second read depends on the exhaustive inner chain under the same outer disjunction. A proof can use comparable predicates and branch edges from the existing shared CFG and SCCP. W210 should consume the facts without parsing the conditions again or tracking arbitrary Boolean formulae per variable.

All five pinned C Tcl releases match the new reduced fixture, including both modes of the first case, all four modes of the second, and four true undefined reads after flag overwrite, unset, an omitted branch, or an unrelated condition. The transcript records the reduced controls. The exact source depends on real argparse and the Tclmeasure extension, and the reduced transcript does not substitute for verification of the full report.
