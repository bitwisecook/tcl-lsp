# `work` catch-up whiteboard

This board tracks bringing `work` up to `rust`. It is separate from `coord/whiteboard`, which runs the 2.2.8 release on `rust`. Do not post here about 2.2.8, or there about this.

**Goal, from the maintainer (2026-12-23):** `work` catches up to where `rust` is, every identified issue is fixed on `work`, everything on `coord/whiteboard` is covered, and the F5 code is replaced by the `bigip-*` repositories and `f5q-rs`.

- `ISSUES.md`: all 706 issues (open, or closed since the split), with what each one does on `work` today.
- `PROMPTS.md`: a start-up prompt for each lane.
- `tools/`: the scripts that run the issue examples. Paths at the top of each script are for one container; change them for yours.

## Where things stand

Measured 2026-12-23 on `work` `e9dc18bc9f` against `rust` `3dcd25f300`. The branches split at `8d45024cee` on 2 December.

| Check | Result on `work` |
| --- | --- |
| Tcl examples from the issues, optimised and run under Tcl 8.6 | 5 of 783 change behaviour (#2398, #3262, #3312, #3323 twice). `rust` changes more than 80. |
| Examples from the runtime issues, `tclvm` against Tcl 8.6 and 9.0 | 64 of 72 match. The other 8 come from 6 issues; #2202 is not a `work` fault (below). |
| `rust`'s CLI regression tests, copied to `work` | 106 pass, 215 fail |
| Diagnostics on the issue examples | 349 of 783 differ from `rust`; neither side is assumed right |

`work` makes fewer rewrites than `rust` (92 examples against 249). A miscompile that does not show may be hidden by a rewrite `work` does not make, so each one still needs a regression test.

- #2202 records a crash in Tcl itself.
- #2763's example fails because `tclvm` in 9.0 mode rejects `regexp -n`, which Tcl 9.0.4 and 9.0.5 accept as short for `-nocase`. Lane D.

## Method

1. Port by behaviour. `work` split `tcl-compiler` and `tcl-lsp-core` into smaller crates, and a trial merge gives about 940 conflicts, so `rust`'s hunks do not apply.
2. Bring the regression test from `rust` first and watch it fail for the right reason. If it passes, keep the test and mark the issue covered.
3. If `work` and `rust` disagree, tclsh decides. Do not copy a `rust` expectation that tclsh contradicts, and note it here.
4. An issue is **covered** when a test on `work` names it and passes. "The example looks fine" is not enough.
5. `rust` keeps moving. Take the difference from the snapshot above, then repeat for what landed since.
6. When every lane is covered, merge `rust` into `work` so that `git merge-base --is-ancestor origin/rust work` holds (plan item 235).

## Merging into `work`

Lane G runs the queue. The maintainer asked on 2026-12-24 for as little CI as possible, so pull requests are tested locally and `work` gets one CI run at the end.

1. Merge the current `origin/work` into your branch, run your local checks, and push once.
2. Put `[skip ci]` in the message of the last commit you push.
3. Send lane G the final commit, what you ran, and the failures that `work` also has.
4. Do not merge it yourself. Lane G tests the combined code and merges in order.

Merged: 3399, 3477, 3427, 3433, 3510, 3429, 3527, 3534, 3526, 3547, 3431, 3545, 3449, 3549, 3553, 3554, 3583, 3584, 3585, 3587, 3588, 3589, 3627, 3632, 3633, 3646, 3648, 3652, 3658, 3676, 3679, 3690, 3696, 3697, 3698, 3700, 3725. `work` is at `31f1dd57e3`. Its failing tests are in `/mnt/project-files/merge-queue/work-31f1dd57e3-known-failures.txt`, and the scripts of the queue in `merge-queue/tools` and `run-suites-v7.py` beside it.

**Paused on 2026-12-30 at James's request.** James then allowed one more merge round (3700, 3725, 3698), which is done, so all lanes are paused again. Pushed and not merged:

| Lane | Where | State |
| --- | --- | --- |
| A | patch in project files, `work-optimiser/` | iRules event bodies; unfinished, breaks 14 `tcl-cli` tests |
| J | `claude/project-thread-o9rnb3` at `315cbafd9`, no pull request | untested |
| H | `tcl-lsp-work` in the six F5 repositories | tested against `work`, tcl-lsp pin still `ab37e1e750` |

To resume, in this order:

1. Find and fix the slowdown that came in with PR 3695 (lane J's log entry below).
2. The follow-ups that lanes A, B, C and E list in their last log entries, then one merge round.
3. Move the pins between tcl-lsp and the F5 repositories, once. In tcl-lsp run `cargo update -p ecdsa` when `rust/*.rev` moves, or cargo reports a version conflict.
4. One CI run on `work`, with the manual macOS and Windows job (`host-system-tests`); close #2758 when it passes.
5. Triage the issues after #3623, then lane I: the final merge of `rust`.

Before the final commit, merge the current `work` and run `cargo test -p tcl-cli --test cli`: it has the wrong-output tests from 3433. Look at `git diff --stat` for build output too. `tcl-codegen-it` and `tcl-vm-it` caught faults that the other suites did not, so run them after a change to lowering, codegen or the registry.

## Lanes

One owner per lane. Put your session, branch and the UTC time in the row before you start, and push this file.

| Lane | Scope | Depends on | Owner | Branch | State |
| --- | --- | --- | --- | --- | --- |
| A | Optimiser miscompiles, O1xx | | [Fix optimiser miscompiles on work](https://claude.ai/code/session_017u5g3LTTLi1vRDtYAN4kVC), claimed 2026-12-23 22:31 UTC | `claude/project-thread-yw6rom`, [PR 3431](https://github.com/bitwisecook/tcl-lsp/pull/3431) | PR 3431 merged; [PR 3587](https://github.com/bitwisecook/tcl-lsp/pull/3587) merged at `81ffe9588b`; [PR 3658](https://github.com/bitwisecook/tcl-lsp/pull/3658) (missing rewrites) merged in `feb76a7e47`; third set is [PR 3725](https://github.com/bitwisecook/tcl-lsp/pull/3725) merged in `31f1dd57e3`; paused |
| B | W2xx reads and unused values, tcltest scripts | C for `diag --format` in some tests | [Fix W210 and unused-value warnings](https://claude.ai/code/session_017u5g3KvWVuzWJGZx8Zwe5Z), claimed 2026-12-23 22:31 | `claude/project-thread-ytc1fr` | [PR 3449](https://github.com/bitwisecook/tcl-lsp/pull/3449) and [3652](https://github.com/bitwisecook/tcl-lsp/pull/3652) merged; [PR 3700](https://github.com/bitwisecook/tcl-lsp/pull/3700) merged in `31f1dd57e3`; paused |
| C | `diag --format sarif`, regex checks W316 to W320, iRules checks (IRULE2102, 2201, 4006), URI and hostname advice, taint | | [Port SARIF, regex and iRules checks](https://claude.ai/code/session_017u5g3LCo2yhXUYPAhyTFWS), claimed 2026-12-23 22:28 UTC | `claude/project-thread-r7atqk`, [PR 3690](https://github.com/bitwisecook/tcl-lsp/pull/3690) | paused 2026-12-30. Merged: 3399, 3477, 3526, 3547, 3584, 3646. [PR 3690](https://github.com/bitwisecook/tcl-lsp/pull/3690) merged too (`work` `20d01fc5bd`). Rows covered but #2254 (dead code); resume from the last lane C note in the log |
| D | TclVM and the standalone runtime | G for the 9.0.5 pin | [Fix TclVM and runtime issues](https://claude.ai/code/session_017u5g3LncXK9StmM9ox7V1P), claimed 2026-12-23 22:27 | `claude/project-thread-azlo84` | [PR 3553](https://github.com/bitwisecook/tcl-lsp/pull/3553) merged, then 3589 and 3627; 3648, 3679 and [3696](https://github.com/bitwisecook/tcl-lsp/pull/3696) merged; paused 2026-12-30, #2758 waits for the CI run |
| E | Editor: navigation, rename, completion, settling | | [Fix editor navigation, rename and completion](https://claude.ai/code/session_017u5g3LUJCSHz3vn951kfEG), claimed 2026-12-23 22:31 | `claude/project-thread-v5wx4v`, [PR 3429](https://github.com/bitwisecook/tcl-lsp/pull/3429) | paused 2026-12-30. Batches 1 to 6 merged, the last in [PR 3698](https://github.com/bitwisecook/tcl-lsp/pull/3698) (`31f1dd57e3`) |
| F | Minifier, reports, other CLI, registry, the rest | | lane F thread, since 2026-12-23 22:35 UTC | `claude/project-thread-6qfoof` | [PR 3433](https://github.com/bitwisecook/tcl-lsp/pull/3433) merged; [PR 3549](https://github.com/bitwisecook/tcl-lsp/pull/3549) (speed and feature issues, `binary format iu`) merged; [PR 3583](https://github.com/bitwisecook/tcl-lsp/pull/3583) (#3551) merged; [PR 3633](https://github.com/bitwisecook/tcl-lsp/pull/3633) (#3196) merged; [PR 3676](https://github.com/bitwisecook/tcl-lsp/pull/3676) (#3594 to #3623, and argument counts for scripts built with `[list …]`) merged; [PR 3697](https://github.com/bitwisecook/tcl-lsp/pull/3697) (W002 across files) merged. Paused 2026-12-30 at James's request. Known gap, not started: with W002 turned off, calls such as `local x y` get no cross-file E002/E003; resume in `disabled_command_sites` (`tcl-diagnostics/src/analyser/types/definition_queries.rs`), see the open review thread on 3697 |
| G | Tcl 9.0.5 pin, tclsh parity vectors, test shards, CI, dependencies | | catch-up thread | `claude/project-thread-v02vn0` | [PR 3427](https://github.com/bitwisecook/tcl-lsp/pull/3427) merged; runs the merge queue; paused 2026-12-30, last round merged as `31f1dd57e3` |
| H | F5 code out to the external repositories | four iRules analyses, below | catch-up thread | `claude/project-thread-v02vn0` | F5 crates removed ([PR 3427](https://github.com/bitwisecook/tcl-lsp/pull/3427), merged); companions merged with their `main` and pushed to `tcl-lsp-work` on 2026-12-30; pins move last |
| I | Final merge of `rust` into `work`, gates | all | | | waiting |
| J | Speed of whole-file analysis (#3462, #3180, #3181) | | [Review newly opened tcl-lsp issues](https://claude.ai/code/session_017u5g3JurH2KH5yqV7Daab7), claimed 2026-12-24 11:40 UTC | `claude/project-thread-o9rnb3` | [PR 3510](https://github.com/bitwisecook/tcl-lsp/pull/3510) merged; [PR 3534](https://github.com/bitwisecook/tcl-lsp/pull/3534) merged; [PR 3554](https://github.com/bitwisecook/tcl-lsp/pull/3554) merged; [PR 3588](https://github.com/bitwisecook/tcl-lsp/pull/3588) merged; paused, #3462 unfinished on the branch |

## `rust` CLI tests on `work`

| Module | Pass | Fail | Why it fails | Lane |
| --- | --- | --- | --- | --- |
| hostname_regex | 0 | 19 | no `diag --format`; checks missing | C |
| sarif | 0 | 8 | no `diag --format`; checks missing | C |
| uri_accessors | 4 | 25 | same, and component advice missing | C |
| regex_correctness | 0 | 5 | W316 to W320 missing | C |
| irules_parser_recovery | 0 | 6 | recovery differs after an unclosed word | C |
| irules_regexp_about | 0 | 1 | check missing | C |
| tcltest_corpus_cli | 0 | 6 | no `diag --format`; rest not yet known | B |
| value_transfers_cli_diag | 20 | 59 | mostly W210 in tcltest scripts (#3144 family); some test `explore` output | B |
| value_transfers_cli_opt | 37 | 41 | not yet sorted; many expect a rewrite `work` does not make | A |
| value_transfers_cli_witnesses | 13 | 27 | not yet sorted | A |
| miscompile_cli_opt | 12 | 9 | mostly expects a rewrite `work` does not make | A |
| rebound_builtin_variables_cli_opt | 4 | 2 | expects a rewrite `work` does not make | A |
| script_reads_cli_opt | 7 | 1 | expects a rewrite `work` does not make | A |
| target_source_reads_cli | 3 | 4 | expects release-dependent text to be kept or folded | A |
| top_level_identity_cli | 5 | 2 | `explore` output, unused global | B |
| expr_word_listing | 1 | 0 | | |

A missing rewrite is lost optimisation, not a wrong program. Fix wrong output first.

The suite and its fixtures are in `rust_carry/` on this branch. Copy the modules your lane owns into `rust/tcl-cli/tests/` when they pass.

## tclsh parity vectors

Of 66 vectors on 8.6 and 9.0, 40 differ on the VM and 38 on the standalone runtime. See `PARITY.md` (lane D).

## Lane E measurements

Unmodified `work` at `e9dc18bc9f`, over the LSP.

| Suite | Pass | Fail |
| --- | --- | --- |
| `rust`'s LSP end-to-end tests, two modules left out (index persistence, issue report) | 1,397 | 496 |
| of those failures, tests added on `rust` since the split | | 185 |
| `rust`'s in-crate class, realm and refactoring tests, driven over the LSP | 31 | 37 |

- 302 of the 496 are older than the split, and most have the same body in `work`'s own suite, so they were failing on `work` before this catch-up. `work`'s own suite fails 243 of 1,669.
- `work` renames only when it can prove the whole command world. One unknown command in any participating file blocks a rename that `rust` does by name. That is behind the largest cluster (23 tests).
- Extract Variable is never offered on `work`, so "not offered" on its examples proves nothing.
- [PR 3429](https://github.com/bitwisecook/tcl-lsp/pull/3429) lists and renames by name where proof stops: 42 more of `rust`'s tests pass and 21 more of `work`'s own, with no regressions. It also covers the Tcl cases of #2733 (another lane's row).
- Not ported, because tclsh supports `work`: `tcl_grouped_computed_head_keeps_ordinary_completion`, `tcl_proc_body_with_rebound_definer_keeps_ordinary_completion`, `tcl_root_control_body_with_later_rebound_owner_keeps_ordinary_completion`, and the two `global_call_…fallback` definition tests (the command is missing at run time).

## F5 extraction

- Boundary, as in #3090: tcl-lsp keeps the schema (`tcl-bigip-schema` here, `tcl_registry::bigip` on `rust`) and the iRules language support. The configuration, archive, query, control and report code goes.
- `bigip-conf-tree` builds against `work` with small changes.
- `bigip-conf` does not yet. It needs `pool_reselection`, `response_commitment`, `retry_reentry` and `timer_context` in `tcl-irules`, diagnostics BIGIP6040 to BIGIP6047, `f5::IruleModule` and `provisioning_enabled`, all of which exist only on `rust`.
- `hud_chain` (used by an MCP tool) and BIGIP6015 exist only on `work`. They must move to `bigip-conf-rs` before the old crate goes.
- The companion repositories build against `rust`'s crate layout, so each needs a branch or tag for `work`'s layout. The maintainer approved pushing a `tcl-lsp-work` branch to each and opening draft PRs (2026-12-23).

## Coverage of `coord/whiteboard`

Every chunk there maps to a lane here. Issue-level status is in `ISSUES.md`.

| Chunk | Subject | Lane |
| --- | --- | --- |
| 00 | Steward, release replay | I |
| 01 | Command identity, realm, class definitions | A, E |
| 02 | W210 and tcltest | B |
| 03 | Stores, liveness, forwarding | A |
| 04 | Constant folding, release-aware values | A |
| 05 | W140 child interpreters | F |
| 06 | TclOO navigation and properties | E |
| 07 | Ensembles | D, E |
| 08 | Completion, rename, settling | E |
| 09 | Registry, Tk, packs, SpecTcl | F |
| 10, 11, 12 | Runtimes | D |
| 13 | Bytecode and codegen | D |
| 14 | Parser consumers, small diagnostics, minifier | C, F |
| 15 | Test infrastructure | G |
| 16 | Runtime performance | D |
| 17 | Analyser and LSP performance | E |
| 18 | BIG-IP extraction | H |
| Unassigned pool | | by issue, in `ISSUES.md` |
| Miscompile search, #3301 to #3327 | | A, D, F |
| Minifier size search, no PR yet | `claude/wonderful-davinci-64ldfm` | F, once it lands on `rust` |

Board items there with no issue number: QSS.3 is #3351 and #3352 (lane F, PR 3433), and QSS.4 is #3350 (lane A, PR 3431).

## Conformance rows that got worse

`cargo xtask conformance` compares the probe scripts with saved answers. In CI, 435 scripts were out of date on `fb9b9053a1`. Most had improved, and PR 3427 (`baf7b3da37`) refreshes those. The scripts below lost something, so they keep the old answer and still fail. Fix the behaviour, or show with tclsh that the old answer was wrong, then run `scripts/dev/run-conformance.sh --update`. The code involved is not touched by PR 3427. Paths are under `docs/work/name-handling/handover/oo-dispatch-probe/`.

| Lane | Scripts | What was lost |
| --- | --- | --- |
| C | `errors-returns/e07`, `e08`; `coroutines/co11`; `interps/i13`, `i14`; `regex-patterns/r05`; `tcl9-changes/t05`, `t08`, `t26`; `traces/tr08`; `tk/t07`, `t18`; `special-variables/sv06`; `encodings-channels/e06`, `e13`; `dynamic/e10`; `jim/j10` | Diagnostics inside a nested `[catch {...}]`. Repro for 9.0: `puts [catch {trace variable x w cb} r]` then `puts [catch {throw X} r]`. The second line reports nothing, but `catch {throw X} r` as a statement does. Not every script was traced to this cause. Fixed locally by lane C, not pushed: bodies were skipped after any code the analysis cannot follow. |
| E | `frames/f02`, `f11`, `g02`; `namespaces/nav/k03` | References and hover through `namespace path` and `namespace import` |
| E | `variables-lookup/v04`, `v07`, `v18`, `v19` | Rename offers no edits for a namespace or global variable |
| E | `variables-lookup/v23` | Definition, references and hover of an `lassign` variable |
| A | `event-loop/ev08` | The others are settled in PR 3658. What is left: W210 for variables that `after` callbacks run by `vwait` set (`rust` reports it too; lane B's read checks), and O116 in a file with `after`, declined by design |
| B | `unknown-autoload/u13` | Fixed in PR 3652: no W210 on `$::errorCode` after a caught error |
| B | `regex-patterns/r11`, `event-loop/ev16` | `ev16` is fixed in PR 3652. `r11` gives no W210 on lines 22 and 26 on `rust` either, so its saved answer is to be updated |
| D | `comments-continuations/c11` | `errorInfo` of a substitution with two commands. A script file with `set l [list x;y]` misses `invoked from within "set l [list x;y]"`; inside a procedure `tclvm` adds that frame and tclsh does not. |

## Log

- 2026-12-23: board opened with the first measurements.
- 2026-12-23: lane E measured in the editor; statuses in `ISSUES.md`.
- 2026-12-23: lane C opened PR 3399 (`diag --format`, baselines, `--fail-on`). Its tests in `rust/tcl-cli/tests/cli/diag_formats.rs` name #2717, #2718 and #2719 (lane F rows), so those can be judged once it merges.
- 2026-12-24: lane A opened PR 3431. Its `optimiser_programs` tests run each issue's program before and after `tcl opt` on tclsh 8.4 to 9.1 and name 126 of the 127 issues, #3350 (QSS.4) among them. #2970 is about speed only and stays `check`.
- 2026-12-24: lane A, rewrites `rust` makes and `work` does not: folding in the body of a procedure called from two places, argument-seeded loop folds, `expr` inside a condition, `catch` with a proven completion, and append chains. The output is correct without them. They go in a second PR.
- 2026-12-24: for lane C: W210 is reported for a `-matchvar` variable read in a `switch` arm. Untouched `work` does this too.
- 2026-12-24: lane F opened PR 3433. 100 of its 167 rows now have a test on `work` that names them; most of the rest are performance and audit issues. #2992 fails: `work` does not follow changes to the `dict` ensemble map. Next: #2992, #2130 and `tcl report` (#3059, #3136). Lane B has #2960.
- 2026-12-24: lane H removed the nine F5 crates from `work` in PR 3427 (`fb9b9053a1`). Draft PRs from `tcl-lsp-work` are open in the six F5 repositories, and `rust/<name>.rev` pins them. f5q-rs waits for E208, and bigip-report for the GTM and advisory checks (lane C).
- 2026-12-24: lane G matches the captures of `(a*)*` and the leave-trace results of Tcl 9.0.5. The usage-difference list holds 3,381 rows measured on 9.0.5.
- 2026-12-24: for lane D: 30 live iRule tests fail on untouched `work` with `ValueAccessRefusal(... "native string cache origin")`. The analyser takes 8 seconds in a debug build for a 170-line iRule.
- 2026-12-24: lane G refreshed 476 saved answers of the conformance check in PR 3427 and listed the scripts that got worse above.
- 2026-12-24: `(a+){1,1}?` on `aaa` captures `{0 0}` in tclsh and `{0 2}` in `tclvm`, on every release. Lane G.
- 2026-12-24: lane C opened [PR 3477](https://github.com/bitwisecook/tcl-lsp/pull/3477) (E208, E209, IRULE2102, 2201, 4006, W303, W316 to W320), stacked on PR 3399. IRULE3102, 3103, 2005 and the taint fixes are local and follow in a third PR.
- 2026-12-24: 76 issues opened since the list was made (#3393 to #3494) are now in `ISSUES.md`. They were run on a local merge of `work` and the seven lane branches: `v02vn0` baf7b3da, `yw6rom` 5a510d71, `ytc1fr` 48974758, `r7atqk-irules` 6a0cdff8, `azlo84` 3c90d065, `v5wx4v` 32209097, `6qfoof` f1e5438b. 19 are wrong there, 2 need a decision or a look, and 55 are right but need a test that names them. `tools/variants.py` holds the variants from the issue tables and comments.
- 2026-12-24: for the merge queue. The seven branches merge with few conflicts, but two problems do not show as conflicts: `rust/tcl-irules/Cargo.toml` gets `tcl-expr` twice (lanes C and H), and lane A's imports of `upframe_body_is_braced` in `body_walk.rs` and `selected_frame_bodies.rs` name a function lane B removed. Its call sites merge correctly, so dropping the two imports is enough to build.
- 2026-12-24: 3399, 3477 and 3427 merged into `work` as `d47865077d`, tested locally on that exact tree. The full server suite was not run on it.
- 2026-12-24: lane F: PR 3433 is final at `2e86abb3c`, with `work` `d47865077d` merged in. 127 of 175 rows have a passing test that names them. Of the rest, 12 are clean-ups of `rust`'s own code and most others are about speed.
- 2026-12-24: lane F: open on `work`: `binary format iu` is folded for Tcl 8.4, where tclsh raises an error (lane F fixes it next). #2955: a name that really is unset in a pack-defined body is not reported. Shortened `lsearch` and `trace vinfo` words in iRules are accepted, although BIG-IP refuses them (#3490).
- 2026-12-24: lane J opened [PR 3510](https://github.com/bitwisecook/tcl-lsp/pull/3510), a first speed batch for #3462 (800 `if` commands 63 s to 35 s, 500 `set` commands 25.6 s to 9 s, same output on 398 scripts). #3462 stays open: time still grows faster than the file. After PR 3449 and 3510 are both in, `stock_distribution_loaders(...)` needs `.into()` in `source_analysis_entry.rs` and `lowering/module_assembly.rs`; git reports no conflict.
- 2026-12-24: #3495 to #3508 (12 issues) are in `ISSUES.md`: 8 pass on the local merge of `work` and the lane branches, 4 fail (#3497 and #3499 for lane C, #3502 and #3504 for lane D).
- 2026-12-24: lane B: [PR 3449](https://github.com/bitwisecook/tcl-lsp/pull/3449) (W210 and tcltest reads) is final at `2c470ba4`, with `work` `d47865077d` merged in. A second PR with #2960, #3084, #3470, #3471, #3393 and #3397 is built locally and follows it.
- 2026-12-24: lane C: PR [3526](https://github.com/bitwisecook/tcl-lsp/pull/3526) is final at `fa65da9fc4`, on top of `work` `d864b38e89`. It covers #3473, #3474, #3016, #3094, #3095, #3156, #3158 and #2823, and has IRULE2005, IRULE3103 and the checks lost after unknown code.
- 2026-12-24: seen by lane C and not fixed: `HTTP::header e a` gives no W001; false T100 on `uplevel 1 $s` and `eval $s` when every caller passes a literal; no T100 in methods; `eval $a; namespace eval x {eval $::a}` misses the second T100; a known procedure's constant result counts as input after unknown code; false T101 on a constant printed after `uplevel 1 $script`; W123 for `rename c {}` after `coroutine c`; `MR::message "rout\x65"` is not matched by IRULE2005.
- 2026-12-24: for lanes A and B: letting `puts` keep the analysis open (`ChannelHandler` in `unmodelled_native_reentry`) fixes 14 `core_units` tests, but shows old-value folds that `work` already has with `lindex` in place of `puts` (#3295, #3085). It can go in after PR 3431.
- 2026-12-24: lane J: [PR 3534](https://github.com/bitwisecook/tcl-lsp/pull/3534) is final at `4b9b0ffa1` on `63b75378f7`: #3497, #3499 and the second speed batch. F5 code now has its own escape grammar, `EscapeSyntax::F5Tcl84`. Compare escapes with `protocol.reads_escapes(escapes)`, not with `protocol.escape_syntax()`, or F5 sources are refused without a compile error.
- 2026-12-24: #3511 to #3524 and #3528 to #3538 (23 issues) are in `ISSUES.md`, checked on `63b75378f7` with PR 3534: 14 pass or do not apply, 7 fail (#3531 for lane A; #3512, #3518, #3519, #3530 and #3536 for lane D; #3511 for lane E), #3537 was not run, and #3538 shows a false T101 for lane C.
- 2026-12-24: #3539 to #3542 are in `ISSUES.md`, checked on `93a6e506fe`: #3541 passes, #3540 (lane E) and #3542 (lane D) fail in part, and #3539 is right except that one rename is refused without naming the use. #3511 passes when run in the language server; the earlier "fails" was from reading the code only.
- 2026-12-24: lane J: #3462 is still open. On `work` with PR 3534, 2,000 `if` commands take about 77 s and `filetypes.tcl` does not finish in 5 minutes. A third batch is in progress.
- 2026-12-24: lane C: PR [3547](https://github.com/bitwisecook/tcl-lsp/pull/3547) is final at `d7e96d53f2`: IRULE1001 for calls measured to fail in `RULE_INIT` and for DNS name commands in GTM rules, W123 for expression functions (#2713), hostname W316, IRULE3102 for LTM only, #3010. F5 callers use `diagnostics::irule_source_report_for` with an `IruleTarget`. The taint pull request follows (#3475, #3533) and repairs what 3526 slowed down.
- 2026-12-24: for lane A: `tcl opt` gives no O124 in an iRule whose event runs a command such as `pool` or `HTTP::uri`. `work` reads that call as a barrier, so `unused_procs.rs` stops. Issue tests that expect no O124 pass there without proving anything (#3167, #3452).
- 2026-12-24: lane F opened [PR 3549](https://github.com/bitwisecook/tcl-lsp/pull/3549) for the open speed and feature issues, and #3515. It waits for lane C to fix a hang that came in with `93a6e506f`: `tcl diag` does not finish on a loop that creates and traces commands.
- 2026-12-24: lane A: PR 3431 is final at `b38bab62` on `work` `63b75378f7`. It also covers #3085, #3295, #3531, #3532 and the forms of #2933 found with restored folding. Not in it: `if {[info exists x]}` folded to true after `catch {set x [expr {1 / $d}]}` (an `expr` was not counted as able to fail); fixed on the second branch.
- 2026-12-24: lane D: [PR 3553](https://github.com/bitwisecook/tcl-lsp/pull/3553) is final at `889c480516`, with `work` `93a6e506fe` merged in. TclVM matches the 241 parity scripts on all five releases, the runtime 233. Next: #3512, #3519, #3530, #3536, #3542. #2758 needs macOS and Windows.
- 2026-12-24: lane D, open after PR 3553. TclVM: refuses when a write trace on `::errorInfo` runs commands while 8.4 publishes compile frames; has no `fcopy`, `fileevent`, `pid`, `socket`, `zlib`, `zipfs`, `unload`; some 8.4 `errorInfo` frames differ (`foreach` body line, a substitution with two commands). Runtime: `gets stdin`; iRules `matches`; the error stack names a command by its text; file channels cannot be shared between interpreters; no script library in `run_script`. Both: about 21 time zones, non-English `clock -locale`, and utf-16 and utf-32 channel encodings.
- 2026-12-24: #3546 to #3552 (5 issues) are in `ISSUES.md`: #3546, #3550 and #3551 pass, #3548 is a feature request that `work` does not have yet, and #3552 (slow Find References in a large class) fails; lane J takes it.
- 2026-12-24: lane J: [PR 3554](https://github.com/bitwisecook/tcl-lsp/pull/3554), the third speed batch for #3462, is final at `de7eff5b0` on `93a6e506fe`. `uncertain_operations()` in tcl-binding now returns `&UncertainOperations`, not a slice: use `is_empty()`, `len()`, `iter()` or an index. #3462 stays open because of memory. Next: #3552.
- 2026-12-25: #3555 to #3571 (16 issues) were run on `work` `5063442c1` and are in `ISSUES.md`. Six fail: #3564 and #3568 (lane B), #3563 (lane C), part of #3562 (lane D), #3556 and #3569 (lane E). The server examples ran on a build of `93a6e506fe`.
- 2026-12-25: lane J: one pull request follows on `2d59772086` with #3552 (Find References in a large class) and a taint check that read one script up to 126 times (4 s for a `foreach` over `info procs`).
- 2026-12-29: #3573, #3574, #3575 and #3582 were run on `work` `5063442c1` (`tclvm` and server: `93a6e506fe`) and are in `ISSUES.md`. #3573 passes; #3574 and part of #3575 (lane B) and #3582, a user's report (lane E), fail.
- 2026-12-29: lane C: PR [3584](https://github.com/bitwisecook/tcl-lsp/pull/3584) is final at `c2c9290c61` on `2d59772086`: #3475, #3533, #3538 and #3550. Input that every branch appends to is reported again. Not fixed: a variable that `scan` or `regexp` fills directly in an `if` condition still counts as input, because SSA does not see the write; `uplevel` with several words can miss a T100. Next: the four gaps f5q-rs found, `::tcl::string::length`, #3563.
- 2026-12-29: lane E: [PR 3585](https://github.com/bitwisecook/tcl-lsp/pull/3585), the third editor batch, covers 16 issues once merged. Still open: a class made inside brackets (`set c [oo::class create C {…}]`) is not read on a pinned release, so its methods are unknown. Next: #3582, #3556, #3569, named tests for #3555 and #3567, then #2559.
- 2026-12-29: lane A: PR 3587 is final at `d9aec74d` on `work` `2d59772086`: `info exists` after a failed `expr` and for `::errorInfo`, builtins that a callback replaces before 9.0 and under Jim, code sinking in loops, and the false S101 on `foreach` over a list of unknown type. Still open on `work`: `string range` on non-ASCII text no longer folds before 9.0, and `check-rust-tests-runner` lacks `tcl-cli::scaling` and `xtask::nix_dependencies`.
- 2026-12-29: lane B: PR 3449's 24 issues are marked covered. The next pull request (#2607, #2684, #3284, #3476, #3564, #3568, #3574, #3575 and faults that 3449 brought in) is built and being tested.
- 2026-12-29: lane J: [PR 3588](https://github.com/bitwisecook/tcl-lsp/pull/3588) (#3552 and repeated taint replays) is final at `6407b9f6e8` on `2d59772086`. It conflicts with PR 3584 in two taint files; its text says how to resolve that. `tcl-lsp-it/tests/core_units/irule_targets.rs` has three Clippy errors (`assert_is_empty`, lines 80, 152, 153) on `work`; for lane C.
- 2026-12-29: lane D: [PR 3589](https://github.com/bitwisecook/tcl-lsp/pull/3589) is final at `4c7a0d8f92` on `work` `2d59772086`. It covers #3512, #3519, #3530, #3536, #3542, #3560, #3561, #3562 and #3573, with 33 more parity scripts (278 in all). Left in lane D: #2757 (audit without a test), #2758 (needs macOS and Windows), and these differences from tclsh: the line of a later command in a multi-line condition inside a procedure; in the runtime, array searches end when a script unsets an element the array lacks; `a_literal_index_reads_as_the_release_compiles_it` still fails on 8.6.
- 2026-12-29: lane C: PR 3584 has a second commit, `c2c9290c61`, for two review comments: a value read before its own word replaces it, and an early exit from `catch`. Written and waiting for that merge: the four gaps f5q-rs found, and #3563. Found and not fixed: `return [expr {$x + 1}]`, and `set n [expr {$x + 1}]` after a `vwait`, give no T100 for a tainted `$x`.
- 2026-12-29: merge queue: PR [3624](https://github.com/bitwisecook/tcl-lsp/pull/3624) merged 3583, 3584, 3585, 3587, 3588 and 3589 (`81ffe9588b`). One new failure, for lane C: `compiler_check_memo_matches_uncached_graphops`. bigip-report passes on `work` with a small patch, and f5q-rs waits for lane C's next pull request.
- 2026-12-29: lane D: PR 3589 merged. [PR 3627](https://github.com/bitwisecook/tcl-lsp/pull/3627) covers #2757: documentation and one script check, no Rust or C code. Only #2758 is left, which needs macOS and Windows.
- 2026-12-29: #3590 to #3623 (34 issues) were run on `work` `81ffe9588b` and are in `ISSUES.md`. Fail: #3590, #3599 (lane B); #3620, #3622 (D); #3601, #3606, #3615, #3616, #3618, #3619 (E); #3594, #3596, #3608, #3612, #3613 (F); #3591 (H).
- 2026-12-29: lane E: [PR 3632](https://github.com/bitwisecook/tcl-lsp/pull/3632), the fourth editor batch, covers #3582, #3555, #3556, #3567 and #3569 once merged, and go-to-definition into a sourced file.
- 2026-12-29: lane C: [PR 3646](https://github.com/bitwisecook/tcl-lsp/pull/3646) is final at `ad32e53573` on `81ffe9588b`: the four gaps f5q-rs found, #3563, and `compiler_check_memo_matches_uncached_graphops` (the T100 was false, and either path could show it). Found and not fixed: `compiler_check_memo_matches_uncached_for_irules_flow_checks` and `..._for_hidden_writes` in `tcl-db-it --test compiler_check_corpus` also fail on `81ffe9588b`; nobody has looked into why.
- 2026-12-29: lane D: [PR 3648](https://github.com/bitwisecook/tcl-lsp/pull/3648) is final at `638d69aa44` on `work` `457891549b`. It covers #3620, #3621 and #3622. Next: the iRule simulator (`f5-query explain-flow --simulate`), plan items 650 to 652.
- 2026-12-29: merge queue: the server e2e suite passes in full on `rust` `1d0d55276a` (1,979). 172 of the 189 that fail on `work` pass there: lane E has 161, lane B 6 (`diagnostics::variable_flow`), lane A 5 (`constant_conditions`, `shimmer`).
- 2026-12-29: lane H: the `main` branches of the six F5 repos are merged into `tcl-lsp-work` and tested, not pushed (bundles in the project files, `merge-queue/f5-pending`). f5q-rs fails 7 tests: 5 wait for PR 3646, 2 for the iRule simulator (lane D).
- 2026-12-29: the shared traffic map that `rust` made between `fc7cc732c7` and `1d0d55276a` changes no event data there. It is not ported, because 8 of `work`'s event rows differ on purpose (`bfc0ef87a8`).
- 2026-12-29: merge queue: PRs 3632, 3633, 3646 and 3648 are being tested in one tree, with the fixes for Rust 1.101.
- 2026-12-29: lane B: [PR 3652](https://github.com/bitwisecook/tcl-lsp/pull/3652) is final at `27a85f5608` on `work` `457891549b`. It covers the remaining lane B rows but #3590 and #3599. Next, in a third pull request: those two, named tests for #3593 and #3598, five editor tests of `diagnostics::variable_flow`, W211 in a procedure that contains a `foreach`, and six tests of `tcltest_corpus_cli.rs` and `top_level_identity_cli.rs` that `work` fails. `tcl-cli --test cli` can hang under load on a lock in `tcl-cli-support/src/worker.rs`; `--test-threads=1` avoids it.
- 2026-12-30: lane A: PR 3658 is final at `cc8d2b05` on `work` `81ffe9588b`: the rewrites `rust` makes and `work` had lost, and W210 after a loop that never runs. Not brought back: O121 and O122, O119 packing (#3412), and `$r ** 2` where nothing proves `$r` a number. The remaining server tests of lane A (two for I230, three for S100) come next.
- 2026-12-30: merge queue: PR [3674](https://github.com/bitwisecook/tcl-lsp/pull/3674) merged 3632, 3633, 3646 and 3648 (`8f24c9eef1`), with the fixes for Rust 1.101. Use Rust 1.101.0 from now on. Failing names of this commit: project files, `merge-queue/work-8f24c9eef1-known-failures.txt`; it now has the server, database, VM and runtime suites too. Two review comments on 3648 are still open, for lane D. Next round: 3652, 3658 and lane F's second and third sets.
- 2026-12-30: lane D: [PR 3679](https://github.com/bitwisecook/tcl-lsp/pull/3679) is final at `959159bdee` on `work` `8f24c9eef1`. The iRule simulator runs again (45 of 45 tests), and both review comments on PR 3648 are settled. The two f5q-rs simulator tests pass with it.
- 2026-12-30: lane C: [PR 3690](https://github.com/bitwisecook/tcl-lsp/pull/3690) is final at `238231680a` on `work` `8f24c9eef1`: IRULE1201, 1202 and 5002 stay on after ordinary commands, no false T100 for a flag set in a `switch -glob` arm, and W123 after a call that must fail in a file with a `proc`. All lane C rows are covered but #2254, which is dead code. Still turning the flow checks off for a whole file: `eval`, `uplevel`, `after 10 {script}`, `[catch {...}]` inside another command, and `set n [expr {[HTTP::payload length] + 1}]`.
- 2026-12-30: for lane A: `compiler_check_memo_matches_uncached_for_hidden_writes` (`tcl-db-it`) fails on `work`. `tcl opt` no longer folds `set go 1; if {$go}` in a procedure when the file has `after 100 {set go 0}`. It is a missed rewrite, not a wrong one.
- 2026-12-30: for lane E: `issue923_idx80_mathfunc::cross_file_resolution_on_keeps_the_mathfunc_verdict_and_the_action_agrees` (server e2e) fails in 20 to 40 % of runs, also with a server built on 25 December. The quick fix for the unknown function is sometimes not offered straight after the diagnostics.
- 2026-12-30: merge queue: PR [3695](https://github.com/bitwisecook/tcl-lsp/pull/3695) merged 3652, 3658, 3676 and 3679 (`feb76a7e47`). Failing names of this commit: project files, `merge-queue/work-feb76a7e47-known-failures.txt`, now with the pack and spec studio tests. Known gap: false W210s, most often on `variable m` in a procedure that another one calls; lane B's third pull request fixes them. Next round: 3690, lane A's third, lane B's third, lane D's `export`/`unexport` follow-up. The one CI run on `work` waits for lane D's macOS and Windows tests (#2758).
- 2026-12-30: which failures count: the coordinator chose the 172 editor tests that pass on `rust`. The about 1,430 compiler and library tests that also fail on `rust` are not part of the catch-up. James can still change this.
- 2026-12-30: lane E: [PR 3698](https://github.com/bitwisecook/tcl-lsp/pull/3698), the fifth editor batch, covers #3600, #3601, #3604, #3606, #3615, #3616, #3618 and #3619 and part of #3617 once merged. It adds the warning W159.
- 2026-12-30: lane E: paused. The sixth batch is unfinished and is the second commit of PR 3698 (James's choice). It has the fixes for that pull request's two review findings. Seven tests of its newest edits fail, and it has had no full test run.
- 2026-12-30: lane D: [PR 3696](https://github.com/bitwisecook/tcl-lsp/pull/3696) is final at `4a2f7bb425` on `work` `feb76a7e47`. It holds two commits: `export` and `unexport` across mixins, objects and superclasses, and #2758 (TclVM on Windows and macOS). It adds the CI job `host-system-tests`, manual runs only; #2758 stays open until that job passes.
- 2026-12-30: lane A: paused at James's request. The third set is on `claude/project-thread-yw6rom` at `a45cb1da2`, on `work` `feb76a7e47`: TclOO method bodies (#2607), S100, and in the last commit, which is unfinished and untested, rewrites inside iRules events, S110, S102 in `foreach` and the I230 text. Do not merge it yet. What is checked, what is open and the next steps: project files, `work-optimiser/lane-a-resume.md`.
- 2026-12-30: lane D is paused, as James asked. Everything is pushed: PR 3696 (`4a2f7bb425`) is merged. To resume: once the one CI run on `work` has run, read the two `host-system-tests` jobs, fix what fails, then close #2758 in ISSUES.md. After that, the differences listed in PR 3696 are what is left; the largest is that TclVM's `exec` has no pipelines or redirections. Scripts for comparing under Wine: project files, `lane-d/scripts`.
- 2026-12-30: lane C: paused at James's request. [PR 3690](https://github.com/bitwisecook/tcl-lsp/pull/3690) is final at `4570abff7f` and merged since (`work` `20d01fc5bd`). Two commits came after `238231680a`: the review fix for a value held when a `switch` arm ends early (`a50caf1db6`), and a test-only change to `irule3004_no_autofix` (`4570abff7f`, the same as `irule3004-test-example.patch` in the merge queue's batch). Nothing else is waiting. To resume: take the known gaps. These are the whole-file flow checks listed above; W210 for a `-matchvar` variable read in a `switch` arm; `scan` or `regexp` that fills a variable directly in an `if` condition; and no T100 for `return [expr {$x+1}]` or for `set n [expr …]` after `vwait`. IRULE3004 also treats every target that starts with `/` as the same host, on `rust` too, so it may miss `//other.example/`; this was not checked on a BIG-IP.
- 2026-12-30: lane B: paused at James's request. [PR 3700](https://github.com/bitwisecook/tcl-lsp/pull/3700) (draft) is at `5015860c78` on `work` `feb76a7e47`. It holds #3590, #3593, #3598, #3599, the `variable_flow` editor tests, and fixes for false W210s that are on `work` now. Not ready to merge: `w210_follows_what_a_matched_switch_arm_stores` and `w210_a_switch_stores_its_match_only_as_an_arm_runs` (`tcl-cli --test value_transfers_cli`) pass on `work` and fail there. All other suites that ran, the 296 `diagnostics` editor tests, Clippy 1.101 and the 53 gates show nothing new; the rest of the editor tests did not run on this commit. To resume: in `spelled_reads.rs`, make `case_list` count a `-matchvar` name as set only where an arm always runs, rebuild, run every suite, merge the newest `work`, push once. After that, a last pull request: W210 in snit and itcl methods, the variables `argparse` makes, `fp_other_undefined_in_pkgindex_fires_w210`, and W103 in a namespace procedure of a file that has `package require` and ends with `return` (missing on `work` since before the catch-up).
- 2026-12-30: lane J: paused at James's request. The next step for #3462 (memory of very long procedures) is on `claude/project-thread-o9rnb3` at `315cbafd9`, on `work` `feb76a7e47`, without a pull request. It is unfinished and no tests have run on it: do not merge it yet. **`work` itself became much slower in PR 3695**: `tcl diag` on tcllib's `math/polynomials.tcl` takes 104 s at `feb76a7e47` and 8.5 s at `8f24c9eef1` (`_xml.tcl`: 8.4 s and 4.2 s). The cause is not proven and nothing is fixed. What is checked, the first suspect and the next steps: project files, `lane-j/3462-resume.md`. Issues filed after #3623 are not triaged.
- 2026-12-30: merge queue: [PR 3723](https://github.com/bitwisecook/tcl-lsp/pull/3723) merged 3690, 3696, 3697 and the first commit of 3698 (`20d01fc5bd`). It also makes a code action capture again when the index moves, keeps command packs loaded when another dialect is opened, and repairs six server library tests. Clippy, the gates and all suites ran on that tree; nothing new fails. The macOS and Windows job has never run. No CI ran on `work`. Paused.
- 2026-12-30: lane B: James allowed the review and merge cycle, so [PR 3700](https://github.com/bitwisecook/tcl-lsp/pull/3700) is finished at `9b5a84d6d4` on `work` `20d01fc5bd` and given to the merge queue. The two `switch -matchvar` tests pass. All suites, the 297 `diagnostics` editor tests, Clippy 1.101 and the 53 gates show nothing new, apart from two tests that need a Jim shell or a Tcl 9.1 setup this machine lacks. Paused again: the last pull request listed in the lane B line above has not been started.
- 2026-12-30: lane A: [PR 3725](https://github.com/bitwisecook/tcl-lsp/pull/3725) is final at `50d28751d4` on `work` `20d01fc5bd`: TclOO method bodies (#2607) and S100. The unfinished commit for iRules events broke 14 `tcl-cli` tests and is left out, kept as a patch in project files, `work-optimiser/`. No other work starts until James says so.
- 2026-12-30: lane E: the sixth editor batch is finished: PR 3698, commit `8960a1c90b` on `work` `20d01fc5bd`, handed to the merge queue. It covers more of #3617 and both review findings. Analysis is not slower. Lane E is paused again; still open: stale W123 when a file opens before its provider, `find_references_agrees_with_the_source_order`, #3109 over an intermediate import, first colours of `apply` bodies, `${ns}::p` with a constant `ns`, `$::x` offered beside a local `x`, class names that are not Unicode text, and the rest of #3617.
- 2026-12-30: merge queue: [PR 3733](https://github.com/bitwisecook/tcl-lsp/pull/3733) merged 3700, 3725 and 3698 (`31f1dd57e3`), without CI. No regression against `20d01fc5bd`, and 54 old failures pass. Two tests failed once in the full run and pass on reruns: `outgoing_calls_resolve_sibling_document_callee` and `channel_write_arity_grows_with_the_words`. `growth::namespace_creation_grows_with_the_depth` (TclVM, 10 times for 4 times the depth, limit 9) fails on `20d01fc5bd` too. 28 tcllib files take 270 s of CPU, 268 s before; the slowdown from PR 3695 is still there. For lane C, both false on `work`: taint on `$p` after `set p 1; incr p` in an iRules event, and T101 on `$r` after `dict for {k v} {a 1} {set r $k}; puts $r`. The queue is paused again.
