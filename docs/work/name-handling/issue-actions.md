# Current naming issue actions

The 3 November external-reporter sweep fixed or guarded #2506, #2503, #2499, #2497, #2289, #2507, #2288 and #2181, and added regressions for the reports already correct on `work` ([issues.md](issues.md#external-reporter-issue-sweep--3-november-2026)). No issue state was changed. #2505's proc-body residual and W105 emission were fixed afterwards.

The 2.2.6 backports landed on `rust` after all required checks passed. The 21
reports received individual commit references and comments and remain open.
The acceptance work below applies to `work`. [Release backports PR #2561](https://github.com/bitwisecook/tcl-lsp/pull/2561)

Reports #2573–#2577 (3 December 2026) were checked against the v2.2.6
release binaries and `work`. Reporter follow-ups are pending for #2573, #2576
and #2577. #2574 and #2575 need backporting to `rust`.

- **#2573** On `work`, an `oo::define` body with two or more methods gave
  each method a lens per member walk: the configuration delta and the
  definition walk both declared the members. `OriginalSourceMemberLedger::declare`
  now keeps one copy of an identical declaration, and the LSP declaration
  list drops non-adjacent duplicates. The reporter's v2.2.6 shape is not yet
  reproduced. `one_lens_per_method_of_an_oo_define_body_2573`
- **#2574** Reproduces on v2.2.6. On `work` the guarded
  `proc ::oo::Helpers::callback` resolves inside a method; a top-level call is
  W123, which matches 8.6. Covered by `tcl91.rs` `callback_*`.
- **#2575** Reproduces on v2.2.6, silent on `work`.
  `no_shimmer_indexing_with_an_lsearch_all_element_2575`
- **#2576** Not reproduced on v2.2.6 or `work`, with `ldset` in the same
  file, another file, imported, qualified, on a namespace path, defined
  later or called from a method.
- **#2577** The reported snippet is silent on both. On `work` a counter linked
  by `global` or `variable` and stepped by `incr` drew T100: `incr` took its
  prior taint through the display label, which a linked cell does not intern.
  It now reads the incremented symbol.
  `a_linked_loop_counter_is_not_tainted_2577` (with a tainted control). A
  read of a linked global this procedure never sets still draws T100, because
  the external-input seed does not reach a read with no represented version.
  The tainted `$x` in `for {…} {$i < $x} {…}` draws nothing on `work` (v2.2.6
  reports it): both condition reads resolve to nothing, so
  `t100_fires_for_tainted_while_and_for_conditions` already fails before this
  change.

Reports #2579–#2590 (4 December 2026) were checked against the v2.2.6
release binaries and `work`. #2579–#2584 reproduce on v2.2.6 and need
backporting to `rust`. The method-reference reports are plan item 599.
[PR #2591](https://github.com/bitwisecook/tcl-lsp/pull/2591) (open, onto
`rust`) closes #2573–#2575, #2579–#2585 and #2588–#2590.

- **#2579** v2.2.6 anchors W214 at 1:1 for an unterminated procedure body. On
  `work`, only E203 is reported.
  `w214_is_silent_for_an_unterminated_procedure_body_2579`
- **#2580–#2582** Silent on `work`.
  `loop_variables_rebound_or_iterating_indices_do_not_shimmer_2580_2583`
- **#2583** The `lseq` form is silent on `work`. The `lsearch -all` index list
  held in a variable still draws S101 on `run_all_checks`, because a no-match
  result is the pure empty string, not a list. Plan item 600 adds an element
  type that holds without a list intrep. The reporter found that #2591 fixes the
  reported forms but not procedure returns, `lrange`/`lreverse`/`lsort`,
  `lmap` bodies or a branch join; item 600 now covers them.
- **#2584** On `work`, `oo::class create $n` registers no class and draws no
  lens. `a_substituted_class_name_has_no_class_lens_2584`
- **#2585, #2588–#2590** On `work`, `readonly_reference_report` counts only
  `my M`, so these method lenses read "References unavailable". In a
  callback-and-dispatch fixture, v2.2.6 finds four references where `work`
  finds two: `work` misses `[self object] M` and `namespace code {my M}`. The
  class lens on `work` also misses `Browser create ::br2`. Plan item 599.

Reports #2644–#2676 (4 December 2026) were triaged the same way.

- **Fixed on `work`:** #2646 (the W100 fix refuses a backslash or unbalanced
  brace), #2649 (W126 reads the SCCP constant), #2653 (a non-ASCII literal
  declines without a release), #2654 (guards through `&&`, `||` and `!`;
  operand reach stays item 635), #2655 (`lreplace_first_past_end_raises`),
  #2659 (one W210 per element read), #2667 (a nameless `$` keeps its
  spelling in the formatter and minifier), #2674 (a literal `{*}` counts
  towards procedure arity), W231 gated on the resolved `lset`, the C
  substitution scanner reading names by the dialect rule (Jim's index rule
  inside `[...]` stays item 633), and `var_refs.rs` advancing by whole
  characters.
- **Found while fixing:** `switch -glob -- x {x {puts $y}}` gives no W210
  while `-exact` does; a procedure that leaves a loop with
  `return -code break` still draws W241 (item 172).
- **Already right on `work`, regression tests added:** #2644, #2647, #2648,
  #2650, #2651, #2652, #2658, #2660–#2664, #2666, #2671, #2676 (Tcl profiles;
  Jim still loses E002, item 35). T101 on procedure parameters under the
  versioned profiles is a regression against v2.2.6 (item 610).
  #2656 and #2657 are silent only because the call is treated as unseen
  code (item 637).
- **Hidden:** #2665, #2668–#2670 (minifier renaming tiers refused; item 625).
- **Design:** #2645 (item 202), #2654 operand reach (635), #2656 (84),
  #2657 (35), #2662 adjacent (172), #2673 (636), #2675 (45), the name-rule
  owner (633). #2672 is deferred engine work (634).

Reports #2594–#2643 (4 December 2026) were triaged against v2.2.6 and `work`
with tclsh 8.4–9.1. No jimsh was available, so Jim rows rest on the Jim
source. Triage reports and repros are kept outside the repository; the plan
items carry the witnesses.

- **Fixed on `work`:** #2624 (minifier quote around `]`), #2601, #2602,
  #2603 (unqualified ancestors), #2605 (`my m` arity), #2620 (a store that
  may raise is kept; O109, O126 and O108 share one proof, item 626), O126
  deleting a procedure's result (`proc p {} {set x 1}`, also on v2.2.6),
  #2639 (exits inside substitutions and computed heads), #2642 (`switch`
  options from the registry). #2640 is items 44 and 45: removing the text
  walk needs one bounds checker.
- **Regression tests added:** #2618, #2619, #2622 and #2623 through
  `release_optimiser_safety.rs` under each tclsh from 8.4.
- **Already right on `work`, regression tests added:** #2597 (most forms),
  #2598 (`after`, `trace`, in-procedure `[list $o m]`), #2614–#2616, #2618,
  #2619, #2622, #2625, #2626, #2628, #2630, #2631, #2633–#2635. #2632 and
  #2637 are pinned but masked: keyword shortening is refused and Convert to
  Switch is disabled for every input. #2621 and #2623 are
  right at the root but the pass no longer reaches the witness.
- **Hidden, not fixed:** #2627, #2629 and #2632 (the minifier tiers are
  refused) and #2636, #2638 and #2641 (Convert to Dict Lookup refuses every
  input). Items 625, 202 and 624.
- **Design:** TclOO references #2594–#2596, #2599, #2600, #2610, #2611
  (items 599, 606, 607, 8, 150, 67); TclOO diagnostics #2604, #2606–#2609,
  #2613 (items 3, 7, 83, 204, 622, 623); #2612 (item 600); #2643 (item
  189). #2617 is deferred engine work (item 627).
- **Regressions on `work` against v2.2.6:** procedure references from
  callbacks, with an exact-looking "0 references" lens (#2610); W307 and W123
  on `my`, `self` and `callback` in method bodies (item 3); an
  `info class methods` call hiding later class references (#2600); O126
  deleting a procedure's result (`proc p {} {set x 1}`, also on v2.2.6;
  item 626). Item 610 seeds its parity run with these.

- **#2290** The current Tclmeasure source and the historical source matching
  the report's line numbers produce neither reported W210 on `work` across
  the five Tcl profiles. The reduced fixture still produces both false
  warnings on the compared `work` baseline. The paired tests protect the two
  genuinely undefined reads. Plan item 554 tracks proving the safe case.
  [Reduced fixture and Tcl results](../../../evidence/tcl/guarded-variable-reads.md)
- **#2242** `work` publishes the pack `cad box` E002 in the tested default
  document. The existing protocol test fails its separate core `string length`
  E003 control. Plan item 555 covers both when a pack is loaded.
- **#2181** The pack's body command and expression variable and operator
  retain their tokens on open, edit and reopen in the native protocol.
- **Jim Tcl** Live editor and project settings have separate protocol checks.
  The existing Jim sample's instance-head W307 on `work` remains an
  acceptance case under item 197. The pinned Jim interpreter resolved the
  method on an instance command. [Jim Tcl execution evidence](../../../evidence/tcl/jim-static-proc-and-object-dispatch.md)

Follow-up validation passed the seven external binding tests, the 15 W101
tests, both Jim configuration tests and the SpecTcl token lifecycle test.
`make check-tcl-evidence` passed. Branch-wide `make rust-check` and
`make prep-pr` validation on `work` remains pending.

[#2286](https://github.com/bitwisecook/tcl-lsp/issues/2286) stays OPEN. Its unchanged original selector ran first in M12 and passed in 71.841791191 seconds within the original 180-second budget. This does not close the complete issue acceptance, other naming consumers or required negative/import/shared-read/refusal obligations. Preserve both original `$absent` expectations and original init/Tcltest/support pairings.

Latest executed ordinary M12 is frozen to `c9e826a23972590699a87d248c43a957858831ee23`: **1,546 controls; 1,133 PASS, 410 FAIL, one TIMEOUT, two NOT_ACCEPTED_RUN_COUNT**. All 1,491 predecessors remain, with four gains, zero prior-PASS regressions and zero drops. The 55 additions are 53 PASS and two FAIL. Seven original EPERM aborts and their exact successful permission repairs remain separate. Two nested Host raw-exit-zero runs remain rejected by the unchanged single-run guard. Its fresh single-job build produced 23 test binaries with zero compiler errors in 678.804699595 seconds. No newer execution follows from this audit.

Runtime174, VM133, Formatter88 and integration55/15 remain **UNEXECUTED**. The full proof checker on frozen 6294 failed with 2,128 structural errors; no current green proof gate exists. Required current owner/proof/generated checks, `make rust-check` and `make prep-pr` remain red or unrun. No PR, issue closure or merge acceptance is supplied.

Only Root updates GitHub, after concrete published source and complete issue-specific acceptance. Closed issues #2287, #2300 and #2450 retain their original scoped published receipts; do not reopen or extend their acceptance from this audit. Preserve their regressions and the other closed-issue cases catalogued in [issues.md](issues.md).

Issue metadata is 449 reads / 97 OPEN / 352 CLOSED as of 2026-10-15 11:06:53 UTC. All 103 additional hits have report-scope classification; current source/selector/acceptance mapping remains separate. No issue state was changed here. Do not infer 97 remaining naming issues or derive migration counts from issues.

Before closing #2286, execute the unchanged original program plus actual positive/negative/import/shared-read/refusal controls with matching original provider libraries/harnesses, retain all assertions/budgets, and establish the full issue acceptance. No closure or PR is warranted now.
