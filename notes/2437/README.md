# #2437 — containers from lrange / lreverse / lrepeat / concat / join

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Research on the same fresh binary as notes/2387.

## Reproduction

`w2437.tcl` (lrange) and `w2437_{lreverse,lrepeat,concat,join,lsort}.tcl` — `set l [BUILDER]; lindex $l 9;
puts [lindex $l 9]` — draw no W230 on auto, tcl8.4 and tcl9.1. Controls `w2437_list.tcl`, `w2437_split.tcl` give W230
at 2:11 and 3:17. Explorer: `l` overdefined, route "declined: no-route: unauthored" (lsort: no semantics at all).
`tcl opt --profile full` folds the lrange witness because the optimiser re-run enables the registry engine.

Oracle (`oracle_builders.tcl`, `out_b_*.txt`): empty line everywhere; 8.4 has no lreverse/lrepeat. Release axes a
route must model: `010` octal through 8.6, decimal from 9.0 (lrange index, lrepeat count); `lrepeat 0 a` errors on 8.5,
empty from 8.6.

## Cause and plan

The diagnostic lattice folds only declared value routes (`registry_engine: false`, compilation_unit.rs ~956), and these
specs declare `ROUTE_UNAUTHORED`. Plan: author direct routes over the shared list core with their release axes
(archived draft `patches/2437-2438/2437-candidate.patch` covers lrange; to be reviewed for base, scope and tests before
use). Do not enable the registry engine for diagnostics: its const_fold callbacks ignore the release (C153).

## Archived draft review (patches/2437-2438/2437-candidate.patch)

Base: unrecorded (checkpoint 07568fd7); `git apply --check` clean on rust ad097fb3. Scope: `lrange` only (route
`LIST_RANGE`, `lrange_from_elements` split from the core, `ConstOps::resolved_index`); the issue also names
`lreverse`, `lrepeat`, `concat`, `join`. Test status: never run; no generated-doc update. Logic checked against
Tcl's lrange rule; kept.

## Change (branch `claude/group10-2437`, commit 0be58fcb on rust ad097fb3)

The draft plus `ListReverseSemantics`, `ListRepeatSemantics` (count under the release's numeral grammar; a
count of 0 or no element only from 8.6, where 8.5 raises; a negative count declines), `ConcatSemantics`,
`ListJoinSemantics`; route ids, catalogue, pinned stamps, value-evaluation.md rows, W230 KCS. Tests
`value_transfers_cli.rs::diag_counts_the_list_a_builder_returns` and
`diag_reads_an_empty_lrepeat_only_where_the_release_returns_it`, each against the pinned tclsh. `lsort`
(no semantics) stays out of scope.

Pending: build, generated `docs/generated/value-transfers.md`, red-first, suites (tcl-registry, tcl-compiler,
tcl-cli, tcl-spectcl), gates, PR.
