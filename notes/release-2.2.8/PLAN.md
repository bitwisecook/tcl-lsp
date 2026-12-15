# 2.2.8 plan (target: the week after v2.2.7)

v2.2.7 was released on 2026-12-12 from `cdf9d6e100`. It includes:
- **#2917** (0a98b0b862), which checks tcltest support against real tclsh, tcltest and jimsh behaviour.
- **#2919** fixes the win32 `unused_mut` error. The PR gate does not compile for Windows.

The release audit started with the tcltest re-check, then worked through miscompiles in `tcl opt`, lost warnings, remaining external reports and editor gaps, and engine parity. The current backlog goal starts with structural issues, continues through correctness and editor behaviour, and ends with performance. Search open and closed issues for each new finding before filing. [Residual issue index](../residual-issues.md)

The v2.2.7 [tcltest baseline](tcltest-baseline/README.md) records the current evidence and deferral reasons for #2117 and #2912–#2915.

## 1. External reports (people other than the maintainer)
- **#2117** (torbenmu): #2917 clears both original screenshots. The imported and qualified early-read controls still miss W210. Deferred with #2913 and #2915 pending ordered, source-mapped reads and bindings for registry-selected tcltest scripts. The shared owner is `crate::realm::HeadVerdict` (S16) and the tcltest registry spec. [Re-check and controls](tcltest-baseline/README.md)
- **#2733** (00mfg): verified complete and closed after #2928 merged at `d3f6e2d34`. The four completion contexts and both original iRules screenshot positions pass on a clean build of merged `rust`. All 78 fresh CLI and settled LSP comparisons, six regression tests and 110 Tcl reference executions passed. [Reported positions and Tcl controls](2733/README.md) [Verification comment](https://github.com/bitwisecook/tcl-lsp/issues/2733#issuecomment-7669910853)
- **#940:** recheck the older preview diagnostic about iterating a braced literal list and compare the explicit `list` control. [Original report](https://github.com/bitwisecook/tcl-lsp/issues/940)
- **#2577** (nico-robert): waiting on the reporter for a full file and their setup. Nothing to do until they reply.
- **#2290** (georgtree): open until 364/501 are withdrawn by a proof rather than the computed-payload fallback. Low priority.

## 2. Programs `tcl opt` miscompiles (output changes)
- **#2822:** merged through #2922 and verified complete on rust `029a79b06`. O126 and W211 now account for the read by `[incr a($k)]`. Owner: `CommandRegistry::variable_write_projection` (`registry.rs` READS_BEFORE_WRITE handles literal names only) and `ir_helpers::variable_write_effects_from_commands`. Mirror #2879's read side (`computed_key_word_array`). [Repros and evidence](../2822/README.md)
- **C217 / #2952** still reproduces when a read-modify-write selects the variable or array name at runtime and loses an earlier store. The fresh replay also shows that the TclVM value path uses the written name as a local slot in a computed `return [incr …]`. The statement and literal controls distinguish the two problems. [Repros and comparisons](../2822/follow-up/README.md)
- **#2263:** a read after `[unset x]` folds to `1` (O102). Deferred to the recorded group 7 owner, whose nested-unbind draft is pending. [Draft and controls](../2263/g7/draft-report.md)
- **#2307:** O109 deletes the final `incr go`. Deferred to the recorded group 10 owner pending C49, the shared implicit-result contract. [Evidence and ownership](../2307/README.md)
- **C211:** merged through #2923 and verified complete on rust `f593e57d4`. An unproven procedure completion keeps `if {[catch {p maybe}]}` intact, with the known normal and error controls still folding. [Repro and verification](c211/README.md)
- **C199:** merged through #2924 at `88b8f77b0` and verified complete. The exact repros and controls matched all 35 comparisons on a clean build of merged `rust`, with fresh CLI and settled LSP diagnostics. The regression and six store-observer controls passed. [Repros and controls](c199/README.md) [Verification comment](https://github.com/bitwisecook/tcl-lsp/pull/2924#issuecomment-7657054134)
- The shared `string is double` numeric reader for **C228 / #2933** fixes the O129 changes for `09` on Tcl 8.5 and 8.6. The current candidate preserves the selected-release and generic outcomes. The existing increment witness still needs to account for the measured Tcl 9 dispatch difference before the gates can finish. [Repros and comparisons](c228/README.md) [Candidate replay](../2933/README.md)
- **C231 / #2933:** O100 and O103 forward an increment result from a different dispatch path. The fresh RC reproduces under Tcl 8.4, 9.0 and 9.1. The registry candidate declines when the possible stores disagree. [Repros and controls](../2933/README.md)
- **C221:** deferred pending the command-table entry proof for sourced code. A sourced replacement for `set` can still lose an observable call through O126. [Repro and ordinary-library control](c221/README.md)
- **#2327:** deferred to the recorded group 7 owner pending the SinkFacts draft. The switch-arm overwrite, nested v2, and `[incr x]` switch-subject cases still change output. [Latest re-check](https://github.com/bitwisecook/tcl-lsp/issues/2327#issuecomment-7616022126)
- **#2410:** deferred to the recorded group 7 owner pending the GlobalWriteInfo linked-writes draft. The `upvar #0` alias and `c` → `twice ::g` cases still forward a stale value across a procedure call. [Latest re-check](https://github.com/bitwisecook/tcl-lsp/issues/2410#issuecomment-7616022442)
- **C187:** merged through #2925 at `2a6f742b1` and verified complete. A clean build matched all 40 comparisons across the five Tcl releases. The regression and both native controls passed on merged `rust`. [Repros and controls](c187/README.md) [Verification comment](https://github.com/bitwisecook/tcl-lsp/pull/2925#issuecomment-7658578380)
- **C188:** the fresh `rust` build reproduces the `99` to `1` rewrite through `parray` and `auto_reset` on Tcl 8.4–9.1. The regression failed first at Tcl 8.4.20. The integrated candidate passes the regression, both crate suites and all 35 fresh comparisons. The review follow-up adds the CLI regression and fixes the four initial Spec Studio CI failures. PR #2926 merged at `b58cd0e25` after 32 successful CI checks and a clean re-review. Verified complete on a clean build of that merge. Both regressions and all 35 fresh comparisons passed. [Repros and controls](c188/README.md) [Verification comment](https://github.com/bitwisecook/tcl-lsp/pull/2926#issuecomment-7661149128) [PR #2926](https://github.com/bitwisecook/tcl-lsp/pull/2926)

## 3. Lost warnings (false negatives)
- **#2823 / C178:** deferred pending shared per-cell reaching writes. The three alias forms miss T100 on Tcl 8.4–9.1, and a clean overwrite through an alias leaves an extra warning. Preserve the earlier-read and unrelated-cell controls. [Fresh repro and controls](2823/README.md)
- **#2913 and #2915:** deferred with #2117. The imported short name reaches an unseen-call marker, and qualified `::tcltest::test` misses the script handling. [Re-check](tcltest-baseline/README.md)
- **#2914:** deferred pending isolation of package loading and namespace import in the binding timeline. The no-import control still misses W210. [Re-check](tcltest-baseline/README.md)
- **#2911 / C186:** deferred for 2.2.8. PR #2927 passed CI, both local gates, 17 focused regressions and 700 rewrite comparisons. Fresh CLI and settled LSP confirm that the PR adds false W140 warnings for C227 and C229 on all five Tcl releases. The two review threads remain open. [Exact reports and controls](2911/target-order/README.md) [Earlier verification](2911/resolved-protected/namespace-removal/README.md) [PR #2927](https://github.com/bitwisecook/tcl-lsp/pull/2927)
- **C227:** deferred pending positioned command substitutions within array indices. The PR warns where `rust` stays clear when a substitution creates a child before the array read. [Array-index report and controls](2911/target-order/README.md)
- **C229:** deferred pending ordered proof of earlier targets in interpreter deletion. The PR warns after a caught error leaves the later child available. [Deletion report and target-order controls](2911/target-order/README.md)
- **C225:** deferred pending a proven runtime list value and position mapping for its selected script. A computed case list still draws W140 although Tcl creates the child on all five releases. [Computed list witness](2911/switch-list/list-with-substitution.tcl)
- **C223:** deferred pending a proof that a called procedure executes an interpreter deletion before a later eval. [Three Tcl witnesses and the uncalled control](2911/deferred-deletion/README.md)
- **C10:** deferred to the recorded group 6 owner pending the loop-selected caller-name effect. All five pinned Tcl releases error at the final `msg` read in [the exact fixture](../2576/group6/a3.tcl), and the valid `a0` control exits 0.

## 4. False warnings and editor gaps
- **#2658/C3:** deferred to the recorded group 6 owner pending the ordered-read and variable-trace proof after a same-command alias write. [Recovery draft and controls](../2658/current-owner-contract.md)
- **C213:** deferred pending existence facts at each ordered variable read. Fresh CLI and settled LSP on `d3f6e2d34` agree on all 85 comparisons. Twenty warn despite successful Tcl runs, and six miss a Tcl error. The before-write and different-frame controls retain W210. [Exact repros and controls](c213/README.md)
- **#2143:** deferred pending per-declaration source and binding-lifetime records for factory-made procedures. Fresh CLI and settled LSP agree on all 35 diagnostic comparisons. Hover and definition are missing on the exact report, and W123 still fires for the braced form and a call before later redefinition. [Exact repro and controls](2143/README.md)
- **#2438/C215 and C224:** verified complete on `rust` `c66259ff8` after PR #2932. The fresh local release candidate passed all 60 CLI and settled LSP comparisons and 300 Tcl rewrite comparisons. W232 points to the reported final index, and both W230 ranges remain. Release-dependent counts retain their native outcomes. Both regressions are on `rust` and #2438 is closed. [Repros and merged verification](2438/README.md) [Verification comment](https://github.com/bitwisecook/tcl-lsp/issues/2438#issuecomment-7684261237)
- **#2912:** deferred pending source-mapped reads within tcltest scripts. W210 still points to the `test` head. [Re-check](tcltest-baseline/README.md)
- **C220:** deferred Tcl 8.4 W210 on a rebound typed increment. [Repro and builtin control](c199/builtin-existence.md)
- **C222:** deferred W210 on a namespace-local `parray` procedure pending resolved variable-read roles. [Repro and comparisons](c188/README.md)
- **C226** (C214 follow-up): verified complete on `rust` `d3f6e2d34`. Fresh CLI and settled LSP stay clear on `proc G {} {uplevel 1 {set from 1}}` across Tcl 8.4–9.1. All 40 fresh comparisons and six existing frame regressions passed. The regression for caller writes is already on `rust` via `4a25ee4670`. [Exact witness and frame controls](c214-w211/README.md)
- [Triaged the 2.2.7 re-check observations](recheck-observations/README.md). C218 is a SpecTcl procedure-frame gap, C219 is a Tcl 9.0 W123 resolution gap, and synthesising pack hover without authored metadata is an editor enhancement. The note records the three deferrals and their controls.

## 5. Engine parity with C Tcl

The [additional reference interpreters](reference-toolchains.md) cover Tcl 9.0.4 for #2177, #2189 and #2275, Tcl 9.1b0 for #2177, and the nine Jim releases for #2658. The [engine parity reference results](engine-reference/README.md) capture the native outcomes for the remaining engine fixtures.

- **#2349:** deferred to the recorded group 2 owner. The prerequisite #2815 merged, and the validated candidate remains local to that owner. The missing 8.4/8.5 wrapper and the standalone `couldn't set match variable` remain open. [Candidate evidence and runtime comparisons](../2349/README.md)
- **#2189:** deferred to the existing package handoff. C82 has a pending child-bootstrap patch. C83 needs an identity rule that preserves registrations across a release pin change. C87 has a pending callback-order patch that needs both runtime adapters and the C88 retry controls. [Package handoff](../handoff/2026-12-08-parallel-groups-2.md) [Child bootstrap](../2189-c82/current/owner.md) [Version identity](../2189-c83/c83-identity-design.md) [Callback order](../2189-c87/c87-single-borrow-assessment.md)
- **#2177:** deferred to the recorded group 9 owner. The remaining controls cover equivalent literal and full-range values (C58), the release-specific `-start` grammar (C22), past-end empty matches (C64) and `case` on 8.4–8.6. [Comparison draft](../2177/compare-review/README.md) [Fresh Tcl reference results](engine-reference/2177) [Product re-check](https://github.com/bitwisecook/tcl-lsp/issues/2177#issuecomment-7616008261)
- **#2269 and #2275:** deferred to the recorded group 2 alias work. #2269 has the pending exact alias-token index for the describe forms. #2275 needs that index to expose `alias` and `aliases` in the child and preserve rename and retirement behaviour. [Alias-token draft](../../patches/2269/candidate.patch) [Fresh Tcl reference results](engine-reference/2269-2275) [#2269 product re-check](https://github.com/bitwisecook/tcl-lsp/issues/2269#issuecomment-7616021142) [#2275 product re-check](https://github.com/bitwisecook/tcl-lsp/issues/2275#issuecomment-7616021451)
- The S1 candidate for **C212 / #2933** fixes Tcl 8.4 reads of `09` and `0x1p3` in both engines. The exact, prefix, hexadecimal range and suffix controls agree on Tcl 8.4–9.1, with the same fresh CLI and settled LSP diagnostics. [Exact witness](engine-reference/c212/README.md) [Candidate replay](../2933/README.md)
- **#3026 / C233 and C236:** Both runtimes refuse `array startsearch` in a fresh build of `2ed70fb85` and `array statistics` in a fresh build of `fb95256f8`. All eight Tcl references finish the search, reject its retired handle and report two entries in four buckets. [Search control](../2936/controls/array-search-members.tcl) [Statistics control](../2936/controls/array-statistics.tcl) [Issue](https://github.com/bitwisecook/tcl-lsp/issues/3026)
- **#3027 / C234:** Both runtimes refuse interp cancel in the 8.6–9.1 rows on a fresh build of 2ed70fb85. Tcl 8.6–9.1 cancel the next evaluation in the child, while Tcl 8.4 and 8.5 refuse the option. [Repro](../2936/controls/interp-cancel-control.tcl) [Issue](https://github.com/bitwisecook/tcl-lsp/issues/3027)
- **#3029 / C235:** In a fresh build at 10a95de46, the standalone runtime drops the default callback and returns an empty handler query. The TclVM default callback works, and its custom callback is absent from the second update after the custom prefix has been set. All eight Tcl 8.4–9.1 reference builds preserve the release-specific option and callback controls. [Repro](../2936/controls/default-bgerror-control.tcl) [Issue](https://github.com/bitwisecook/tcl-lsp/issues/3029)

## 6. Structural follow-ups

S1 `NumberRead` (C212, C228, C158), S24 the `DocumentCommandSurface` fold, and S26 `BodyUnit::execution_namespace`. The full list is in `notes/pr-train/2026-12-09-merge-train.md`.

S2 merged through [PR #3024](https://github.com/bitwisecook/tcl-lsp/pull/3024) at `b5111f380` after green CI and clean review. The fresh merged build passed 830 crate tests and doctests, all 14 product comparisons and all 84 rewrite comparisons. [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2934#issuecomment-7707797259) [Evidence and controls](../2934/README.md)

S14 merged through [PR #3020](https://github.com/bitwisecook/tcl-lsp/pull/3020) and passed the clean rust replay at be00f1758. [Evidence and controls](../2941/README.md)

S10 merged through [PR #3021](https://github.com/bitwisecook/tcl-lsp/pull/3021) and passed the clean rust replay at `9e1c5040d`. [Evidence and controls](../2939/README.md)

S8 merged through [PR #3022](https://github.com/bitwisecook/tcl-lsp/pull/3022) and passed the clean rust replay at `e3cdf459a`. The parse endpoints, source traces, evaluation traces and 22 focused regressions passed. The separate standalone continuation position remains C230. [Evidence and controls](../2938/README.md)

S4 merged through [PR #3025](https://github.com/bitwisecook/tcl-lsp/pull/3025) at `76e4e124c` after 32 passing checks and a clean review. The fresh merged replay passed 96 diagnostic pairs, 192 targeted runtime comparisons, eight complete errorInfo controls and 70 regression tests. #2935 is verified complete and closed. [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2935#issuecomment-7711246121) [Repros and results](../2935/README.md)

S6/S25 merged through [PR #3028](https://github.com/bitwisecook/tcl-lsp/pull/3028) at `fb95256f8` after 32 passing checks and clean review. The fresh `rust` build passed 84 CLI and settled LSP comparisons, 73 exact engine controls and 145 focused regressions, including the real WASM first-use fuel test. #2936 is verified complete and closed. Public array and interpreter member parity remains in #3026, #3027, #3029, #2269 and #2275. [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2936#issuecomment-7716834520) [Registry evidence](../2936/README.md)

S7 merged through [PR #3030](https://github.com/bitwisecook/tcl-lsp/pull/3030) at `06e0bc15a` after 32 passing checks and clean review. Both local gates passed. The fresh merged build repeated all 45 CLI, settled LSP, Tcl and engine comparisons and passed 14 focused guard checks. #2937 is verified complete and closed. [Namespace controls](../2937/README.md) [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2937#issuecomment-7718490884)

S19 / #2943 was already on `rust` through `ca43e8791`. Fresh `fb95256f8` products passed all 72 diagnostic pairs and TclVM transcripts across Tcl 8.4–9.1, and all five existing #2289 regressions passed. #2943 is verified complete and closed. [Load-order evidence](../2943/README.md) [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2943#issuecomment-7718083378)

The wider backlog includes these older open structural reports.

- **#1796 and S15 / #2942:** verified complete and closed after [PR #3031](https://github.com/bitwisecook/tcl-lsp/pull/3031) merged at `e1dd49daf`. The clean merged build passed all 168 CLI/LSP comparisons, 128 TclVM controls, 1,104 Tcl rewrites, six CLI regressions and 52 compiler regressions. [Frame and alias controls](../2942/README.md)
- **#2940 / S11:** [PR #3032](https://github.com/bitwisecook/tcl-lsp/pull/3032) merged at `d74864b26` after 32 passing CI checks and a clean review. Fresh merged products passed all eight CLI/LSP and interpreter controls, 27 thread tests, one runtime-profile test and four context controls. S11 is verified. The issue stays open for C175 in the performance queue. [Profile inheritance evidence](../2940/README.md) [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2940#issuecomment-7725200755)
- **#2944 / S20–S21:** the dedicated worktree baseline at `e1dd49daf` passed all 64 CLI/LSP and TclVM comparisons across eight reference releases. The new regression failed for the missing loop view at `559c21caf`. The regression passed on `3fcb00263` with both loop verdicts and starting values. CLI and settled LSP diagnostics agreed in all 136 rows, and TclVM matched the corresponding Tcl transcripts. All eight W304 edit controls passed. All 10,715 compiler tests, both local gates and 30 smoke tests passed. [PR #3033](https://github.com/bitwisecook/tcl-lsp/pull/3033) has a clean review on `3fcb00263`, with CI running. [Loop and deferred diagnostic controls](../2944/README.md)
- **#2945 / S23:** fresh `d74864b26` products reproduce the duplicate notice in all five two-root cases and a changed set after removing the unused alias on both watched-file profiles. The fail-first regression at `21688a3da` found two copies where it expected one. All 28 discovery tests passed at `132d5395d`. The fresh candidate replay is running. [Pack identity repro](../2945/README.md)
- **#1956 and #1655:** exploratory LSP replay reproduces the missing Clay class and `connect` navigation in Tcllib `httpd.tcl`. The `cat.tcl` method control passes. The computed Clay factory is absent in the original and with both known factory-prefix blockers removed from the helper. [Class navigation evidence](../1956/README.md) [Factory prefix evidence](../1655/README.md)
- **#1710:** the exploratory Tk preview and CLI/LSP geometry controls pass. Audit the Tk release inventory and remaining integration criteria. [Tk controls](../1710/README.md)

## Before the RC

Completed on the clean local `2.2.8-rc.1+gc66259ff` build. The 28-report replay matched 405 product checks and 368 Tcl and Jim runs. The ten #2117 early-read gaps reproduced. The final GitHub sweep found no issues opened since 2026-12-12. [RC verification](rc-verification/README.md) [Report inventory](rc-external-inventory.md)

## After the RC

The [residual issue index](../residual-issues.md) links the remaining correctness, performance and structural work to GitHub.

## Blocked
- #2324, #2453 and #2544: need a design decision.
- #2551: needs group 8's caller-frame slice.
- #2577: waiting on the reporter.
