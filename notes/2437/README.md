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

## Review on the build (2026-12-09)

Rebased onto rust c15ee09e as `eaf9dac2`; red-first (`red.log`, `red-test.log`): with rust's eleven product files
both CLI tests fail (`tcl8.4: set l [lrange {a b c d e} 0 2]`, `left: []`, `right: [2, 3]`), CLI and settled LSP give
0 diagnostics on all five repros.

The first suite run found three things:

1. `optimiser::propagation::tests::o129_concat_trailing_backslash_space_word_is_not_folded` failed: the `concat` route
   now answers for O129 (`const_subst::registry_route` before `run_const_fold`), and `literal_words` passes a braced
   word's interior with its backslash. The shared `trim_concat_element` kept a byte after a trailing backslash only for
   an odd backslash run; C (`tclUtil.c` 8.5–9.1: `elemLength += trimr && (element[elemLength - 1] == '\\')`) puts one
   trimmed byte back whatever the run. `oracle_concat_backslash.tcl`: identical on 8.4–9.1 (`a {b\\   } c` ->
   `a b\\  c`, util.test util-4.3). Fixed the core (VM `concat`/`concatStk` share it); new core test red on the old
   trim, green on the fix; O129 test now asserts tclsh's folded word; VM `run_script.rs` test gains util-4.3.
2. `diag_counts_the_list_a_builder_returns` failed on my own table: `lrepeat 010 a` is short (8) before 9.0, so the read
   is past the end there, the opposite of `lrange … 010 end`. Rows now carry which side is past the end.
3. 8.5 `Tcl_ConcatObj` joins canonical lists as one list (8.4 only list objs without a string rep, and 8.4 never quotes
   a leading `#`; 8.6+ bails to the string path on a `#`-led later list): `concat [list foo] [list #]` is `foo #` on
   8.4/8.5 and `foo {#}` from 8.6. The route declines under 8.5 or no release when a word after the first starts `{#`
   or `\#`. O129 test red (`["{foo {#}}"]` under tcl8.5) then green. `builders-render*.tcl` + `_tclsh*/_opt*`: every
   `tcl opt` fold equals tclsh on 8.4–9.1.

Also `tcl-spectcl` `cache::tests::evaluated_rows_replay_templated_packs_and_respect_trust` failed once
(`cache_dir.entries().is_empty()`), passed alone: pack-loading tests outside `REDIRECT_LOCK` can write a `.pack` into
the redirected dir. Deterministic in the full lib run (3/3 on the branch, 2/2 on rust c15ee09e with `rust/` swapped
back), passes alone; CI's nextest hides it. Pre-existing: finding C191.

Second suite run (`--no-fail-fast` added: plain `cargo test` stops at the first failing binary, so a red crate hides
its later binaries; every earlier PR's suites were green, so all their binaries ran):
`core_analyses::variable_shape::fold_join_diverges_overdefined` pinned the missing `join` fold, which this change
closes; now `fold_join` asserts tclsh's `a,b,c`. Five `tcl-vm` `cross_version_vars_e2e` byte-unit tests failed because
the background shell had no locale (tclsh 8.4 read the source as ISO-8859-1); they pass under `C.UTF-8`, which the
pipeline now pins (GitHub runners default to a UTF-8 locale).

Lead, unverified: `codegen/emitter/bytecoded.rs::concat_cmd` and `const_fold::fold_concat` trim with Rust `str::trim`
(Unicode whitespace) where `CONCAT_TRIM_SET` is ASCII ` \f\v\r\t\n`; tclsh 9.0 keeps a leading U+3000.


## Validation (commit 7b296eb9 on rust c15ee09e, PR #2877)

- Red: `red.log`, `red-test.log` (both CLI tests fail; CLI and settled LSP 0 diagnostics on all five repros); trim core
  test red on the old trim; O129 8.5 test red (`["{foo {#}}"]`).
- Green: `green-test.log`, `green-probes.log`: CLI and settled LSP report W230 at 2:11 and 3:17 on all five repros.
- Suites (`suites.txt`, `--no-fail-fast`, `C.UTF-8`): tcl-cmd-core 204, tcl-registry 1470, tcl-compiler 10529, tcl-vm
  1752, tcl-cli 355, tcl-lsp-core 3712, tcl-spectcl 482 + the pre-existing C191 failure.
- `cargo xtask value-transfers --check` OK; `make rust-check` and `make prep-pr` pass (the first rust-check caught
  `clippy::similar_names` on `list`/`last` in `ListRangeSemantics`; renamed `container`).

## Codex P1 on PR #2877 (lrepeat allocates before the budget)

Real: `value_size::charge` measures only under an embedder's value-size limit and `ConstOps` sets none, so the route
built a count-sized list before `new_list` charged it, and looped a count with no element uncharged. tclsh
(`lrepeat-range.tcl`): 8.6 reads the count as a C int (2147483648 -> bad count "-2147483648", 4294967296 -> too large),
9.0/9.1 accept them; `lrepeat 1000000000000` is `<>` on 9.1, an error on 8.5 (needs a value) and 8.6.
Fix `7e34fc9c`: the core returns the empty list at once for a count of 0 or no element; the route charges its
elements (work) and bytes before the core, `join` its result bytes, and a count past 2147483647 declines under no
release from 9.0. Test `value_transfers::list_builders_charge_their_result_before_building_it`: red on the old code
under `ulimit -v 4000000` (`codex-p1-red.log`: `memory allocation of 24000000000 bytes failed`, abort), green after.
Suites in wt-2437: tcl-cmd-core 204, tcl-registry 1471, tcl-vm 1750 (+2 needing the pinned 9.0.5 source tree under
`tmp/`, absent from that worktree; they pass in the main worktree). Disk filled during prep-pr there; reran gates in
the main worktree.
Main worktree, `p1-suites-gates.txt` (--no-fail-fast, C.UTF-8): tcl-vm 1752 (all, the 9.0.5 tree present),
tcl-compiler 10529, tcl-cli 355; vt check OK; rust-check and prep-pr pass on 7e34fc9c. Pushed 7e34fc9c to PR #2877;
replied on Codex thread 4852154652 (reply 4852917487) and resolved it; PR body updated.
