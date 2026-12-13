# 2.2.8 plan (target: the week after v2.2.7)

v2.2.7 was released on 2026-12-12 from `cdf9d6e100`. It includes:
- **#2917** (0a98b0b862), which checks tcltest support against real tclsh, tcltest and jimsh behaviour.
- **#2919** fixes the win32 `unused_mut` error. The PR gate does not compile for Windows.

Start with the tcltest re-check. Then work through miscompiles in `tcl opt`, lost warnings, remaining external reports and editor gaps, and engine parity. Structural follow-ups come only when a fix needs them.

The v2.2.7 [tcltest baseline](tcltest-baseline/README.md) records the current evidence and deferral reasons for #2117 and #2912–#2915.

## 1. External reports (people other than the maintainer)
- **#2117** (torbenmu): #2917 clears both original screenshots. The imported and qualified early-read controls still miss W210. Deferred with #2913 and #2915 pending ordered, source-mapped reads and bindings for registry-selected tcltest scripts. The shared owner is `crate::realm::HeadVerdict` (S16) and the tcltest registry spec. [Re-check and controls](tcltest-baseline/README.md)
- **#2733** (00mfg): completion is still missing inside a proc in `namespace eval`, a `switch` arm, a `catch` body and an `oo::class` method body. A clean build of `b58cd0e25` reproduced all four contexts and confirmed the reporter’s iRules positions. The candidate restores all four contexts across the reported profiles. The updated candidate preserves the receiver's own command in the `eval` control. All 78 fresh comparisons, six focused regressions, three crate suites and both pre-PR gates passed. PR #2928 merged at `d3f6e2d34` after green CI, green Performance and clean review. The 110 Tcl reference runs matched again on the merge checkout. Fresh CLI and settled LSP verification are pending. [Reported positions and Tcl controls](2733/README.md) [PR](https://github.com/bitwisecook/tcl-lsp/pull/2928)
- **#2577** (nico-robert): waiting on the reporter for a full file and their setup. Nothing to do until they reply.
- **#2290** (georgtree): open until 364/501 are withdrawn by a proof rather than the computed-payload fallback. Low priority.

## 2. Programs `tcl opt` miscompiles (output changes)
- **#2822:** merged through #2922 and verified complete on rust `029a79b06`. O126 and W211 now account for the read by `[incr a($k)]`. Owner: `CommandRegistry::variable_write_projection` (`registry.rs` READS_BEFORE_WRITE handles literal names only) and `ir_helpers::variable_write_effects_from_commands`. Mirror #2879's read side (`computed_key_word_array`). [Repros and evidence](../../2822/README.md)
- **C217:** A read-modify-write whose variable or array name is entirely runtime-selected can still lose an earlier store. Deferred pending the dynamic-name read projection. [Repros](../../2822/follow-up)
- **#2263:** a read after `[unset x]` folds to `1` (O102). Deferred to the recorded group 7 owner, whose nested-unbind draft is pending. [Draft and controls](../../2263/g7/draft-report.md)
- **#2307:** O109 deletes the final `incr go`. Deferred to the recorded group 10 owner pending C49, the shared implicit-result contract. [Evidence and ownership](../../2307/README.md)
- **C211:** merged through #2923 and verified complete on rust `f593e57d4`. An unproven procedure completion keeps `if {[catch {p maybe}]}` intact, with the known normal and error controls still folding. [Repro and verification](c211/README.md)
- **C199:** merged through #2924 at `88b8f77b0` and verified complete. The exact repros and controls matched all 35 comparisons on a clean build of merged `rust`, with fresh CLI and settled LSP diagnostics. The regression and six store-observer controls passed. [Repros and controls](c199/README.md) [Verification comment](https://github.com/bitwisecook/tcl-lsp/pull/2924#issuecomment-7657054134)
- **C221:** deferred pending the command-table entry proof for sourced code. A sourced replacement for `set` can still lose an observable call through O126. [Repro and ordinary-library control](c221/README.md)
- **#2327:** deferred to the recorded group 7 owner pending the SinkFacts draft. The switch-arm overwrite, nested v2, and `[incr x]` switch-subject cases still change output. [Latest re-check](https://github.com/bitwisecook/tcl-lsp/issues/2327#issuecomment-7616022126)
- **#2410:** deferred to the recorded group 7 owner pending the GlobalWriteInfo linked-writes draft. The `upvar #0` alias and `c` → `twice ::g` cases still forward a stale value across a procedure call. [Latest re-check](https://github.com/bitwisecook/tcl-lsp/issues/2410#issuecomment-7616022442)
- **C187:** merged through #2925 at `2a6f742b1` and verified complete. A clean build matched all 40 comparisons across the five Tcl releases. The regression and both native controls passed on merged `rust`. [Repros and controls](c187/README.md) [Verification comment](https://github.com/bitwisecook/tcl-lsp/pull/2925#issuecomment-7658578380)
- **C188:** the fresh `rust` build reproduces the `99` to `1` rewrite through `parray` and `auto_reset` on Tcl 8.4–9.1. The regression failed first at Tcl 8.4.20. The integrated candidate passes the regression, both crate suites and all 35 fresh comparisons. The review follow-up adds the CLI regression and fixes the four initial Spec Studio CI failures. PR #2926 merged at `b58cd0e25` after 32 successful CI checks and a clean re-review. Verified complete on a clean build of that merge. Both regressions and all 35 fresh comparisons passed. [Repros and controls](c188/README.md) [Verification comment](https://github.com/bitwisecook/tcl-lsp/pull/2926#issuecomment-7661149128) [PR #2926](https://github.com/bitwisecook/tcl-lsp/pull/2926)

## 3. Lost warnings (false negatives)
- **#2823 / C178:** deferred pending shared per-cell reaching writes. The three alias forms miss T100 on Tcl 8.4–9.1, and a clean overwrite through an alias leaves an extra warning. Preserve the earlier-read and unrelated-cell controls. [Fresh repro and controls](2823/README.md)
- **#2913 and #2915:** deferred with #2117. The imported short name reaches an unseen-call marker, and qualified `::tcltest::test` misses the script handling. [Re-check](tcltest-baseline/README.md)
- **#2914:** deferred pending isolation of package loading and namespace import in the binding timeline. The no-import control still misses W210. [Re-check](tcltest-baseline/README.md)
- **#2911 / C186:** reproduced missing W140 on `interp eval` inside `[...]` on a fresh build of `rust` `2a6f742b1`. The candidate uses the existing interpreter handlers and passes 115 fresh comparisons plus 15 earlier #2289 checks. The compiler and LSP suites and both pre-push gates passed. [PR #2927](https://github.com/bitwisecook/tcl-lsp/pull/2927) is open at `5fd5a84d7`. The new head covers the W140 miss after a definite deletion and passes all 205 comparisons, six focused regressions, three crate suites, and both pre-PR gates. Performance passed on this head. Review identified a remaining W140 after an error stops a standalone catch before deletion. The 45 Tcl reference runs distinguish that case from a deletion that ran. CI passed on this head. The local protected-script fix passes seven regressions and all 250 fresh product comparisons. Follow-up testing reproduced the false W140 when an error in the first substitution aborts deletion in a later substitution of the same protected command. The updated candidate passes all seven regressions and 285 fresh CLI and settled LSP comparisons across Tcl 8.4–9.1. The compiler, registry and language-server suites passed 10,721, 1,487 and 2,547 tests. Both local gates and all 30 smoke tests passed on fc6bc1cb7. Merging current rust required regenerating the registry ledger. The integrated candidate 07e29ffe5 repeated all 285 fresh CLI and settled LSP comparisons. The crate suites and gates are running on that commit before push. [Additional repro and Tcl controls](2911/substitution-order/README.md) [Exact repro and Tcl controls](2911/README.md)
- **C10:** deferred to the recorded group 6 owner pending the loop-selected caller-name effect. All five pinned Tcl releases error at the final `msg` read in [the exact fixture](../../2576/group6/a3.tcl), and the valid `a0` control exits 0.

## 4. False warnings and editor gaps
- **#2658/C3:** deferred to the recorded group 6 owner pending the ordered-read and variable-trace proof after a same-command alias write. [Recovery draft and controls](../../2658/current-owner-contract.md)
- **C213:** W210 and an earlier substitution in the same command. The issue worktree starts at `d3f6e2d34`. All 85 native Tcl runs establish the expected behaviour, including the Tcl 8.4 increment control. Fresh CLI and settled LSP recheck pending. [Exact repros and controls](c213/README.md)
- #2143: definition and hover for a factory-made proc; a braced factory body still gets W123.
- #2438/C215: `string index [string repeat a 3] 9` gets no W232.
- **#2912:** deferred pending source-mapped reads within tcltest scripts. W210 still points to the `test` head. [Re-check](tcltest-baseline/README.md)
- **C220:** deferred Tcl 8.4 W210 on a rebound typed increment. [Repro and builtin control](c199/builtin-existence.md)
- **C222:** deferred W210 on a namespace-local `parray` procedure pending resolved variable-read roles. [Repro and comparisons](c188/README.md)
- A spurious W211 on `set from 1` inside `proc G {} {uplevel 1 {set from 1}}` (found during C214).
- [Triaged the 2.2.7 re-check observations](recheck-observations/README.md). C218 is a SpecTcl procedure-frame gap, C219 is a Tcl 9.0 W123 resolution gap, and synthesising pack hover without authored metadata is an editor enhancement. The note records the three deferrals and their controls.

## 5. Engine parity with C Tcl

The [additional reference interpreters](reference-toolchains.md) cover Tcl 9.0.4 for #2177, #2189 and #2275, Tcl 9.1b0 for #2177, and the nine Jim releases for #2658. The [engine parity reference results](engine-reference/README.md) capture the native outcomes for the remaining engine fixtures.

- **#2349:** deferred to the recorded group 2 owner. The prerequisite #2815 merged, and the validated candidate remains local to that owner. The missing 8.4/8.5 wrapper and the standalone `couldn't set match variable` remain open. [Candidate evidence and runtime comparisons](../../2349/README.md)
- #2189: C82, C83 and C87.
- #2177: C58, C22 and C64; `case` on 8.4–8.6.
- #2269 and #2275: the `interp alias` describe forms, and `alias`/`aliases` in the child.
- C212: `string is double` on 8.4.

## 6. Structural follow-ups (only when a fix above needs them)
S1 `NumberRead` (C212, C158), S14 `ElementKey` into `tcl-syntax::naming` (#2822), S19 retiring #2844's `CallGraph`, S24 the `DocumentCommandSurface` fold, and S26 `BodyUnit::execution_namespace`. The full list is in `notes/pr-train/2026-12-09-merge-train.md`.

## Before the RC

Run the [external-report inventory](rc-external-inventory.md) on the fresh candidate and reconcile issues opened since 2026-12-12.

## Blocked
- #2324, #2453 and #2544: need a design decision.
- #2551: needs group 8's caller-frame slice.
- #2577: waiting on the reporter.
