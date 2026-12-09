# #2268 — group 7 (2026-12-09)

## Archived draft review

The draft is in draft-report.md, written by the group 7 subagent on 2026-12-08 and not compiled at the time.
- Scope: `scan_var_read_role_names` (var_refs.rs) spells pieces with `segmenter::word_piece`, plus a unit test and a cli test.
- Base: the draft was written on a44291bb2 and fast-forwarded with `git merge --ff-only --autostash` onto
  248d78d25, then onto c15ee09e0. Both applied cleanly.
- Test status: the draft was never built or run. It is built and run below.

## Baseline (origin/rust c15ee09e0, `ci` build tcl-ci-base-2415 — the same base)

`tcl_probe.py diag --show-suppressed --dialect tcl8.6 --dialect tcl9.0 --tcl-bin tcl-ci-base-2415 repros/*.tcl`
(probe-diag-base-c15ee09e0.txt) reports W211 `Variable 'a(x)' is set but never used` at 1:18 on six shapes,
under both dialects. These are false, because the read uses `a(x)` when `k` is `x`:
- ie-if, ie-puts and ie-return (`info exists a($k)` in if, puts and return);
- ie-braced (`a(${k})`);
- ie-cmdkey (`a([lindex x 0])`);
- set-read (`[set a($k)]`).

The control ctl-literal-y (`info exists a(y)`) reports a correct W211 at 1:17. The shapes `$a($k)`,
`set v $a($k)`, `array get/names/size` and `parray` are already silent.

`pair.py --tcl tcl-ci-base-2415 repros/*.tcl` gives 65/65 SAME (pairs-base-c15ee09e0.txt). O109/O126 keep the
store on base, so the defect is the diagnostic alone, and red-first goes through `tcl diag`.

## The draft was incomplete

With the draft alone (the var_refs.rs `word_piece` change), the cli test went from red to still red at
`return [info exists a($k)]`: `the read uses a(x): [(1, 18, "W211")]`. A `return` value becomes a
`Terminator::Return`. Its def-use reads (`def_use::terminator_read_vars`) scan only `$` forms. Its nested
commands' name reads come from the `<word-effects>` statement that `push_embedded_control_effects` places
before the terminator, and those are `ir_helpers::variable_read_effects_from_commands`, the registry read
projection. The projection marks a substituted name word opaque and names nothing.

More base shapes from this path (repros/): return-set (`return [set a($k)]`), foreach-list and switch-str.
The draft already fixed foreach-list and switch-str, because the statement's own scanner uses carry them, but
not return-set.

## Fix (wt-2268 on c15ee09e0)

- var_refs.rs: the draft's `word_piece` spelling in `scan_var_read_role_names`.
- tcl-registry `VariableReadProjection` gains `unnamed_argument_indices`: the argument indices of the read words
  it could not name. They come from the same `arg_indices_for_role_words` query that picks the read words.
- ir_helpers.rs `variable_read_effects_from_commands`: for each unnamed index whose word is `base(<key>)` with
  a literal base (`computed_key_array`: not expanded or braced, `split_element_ref`, and no `$`, `[` or `\` in
  the base), it adds a read of `base`.
- Tests:
  - var_refs unit test `a_computed_key_name_role_read_reads_the_array`;
  - registry `variable_read_projection_names_a_destroyers_targets`, extended: `unset -nocomplain -- a $x` →
    `[3]`, and `info exists $x` → `[1]`;
  - cli `a_computed_key_or_whole_array_read_uses_every_element`, with 15 read shapes plus the literal-key control.

Red (`git apply -R 2268-fix.patch`, the product files only): exit 101, `the read uses a(x): [(1, 18, "W211")]`
(red.log). Green: cli test, var_refs unit test and registry unit test all `ok` (green.txt).

Suites, one at a time:
- tcl-registry: 23 bins, 1470 passed;
- tcl-compiler: 69 bins, 10529 passed;
- tcl-cli: 19 bins, 354 passed;
- tcl-lsp-core: 40 bins, 3712 passed;
- all 0 failed, exit 0.

CLI probe with `--require-fresh` (probe-diag-fixed.txt): the false W211 is gone on all 9 base shapes. The
control ctl-literal-y keeps W211 at 1:17, and ctl-return-dynamic keeps its base W212.
Pairs with the fixed debug build: 90/90 SAME (pairs-fixed.txt).

Settled LSP (`tcl_probe.py lsp --settle diagnostics`) on ie-if, ie-return, return-set, foreach-list, switch-str,
set-read and ctl-literal-y:
- Fixed server, `--require-fresh` (probe-lsp-fixed.txt): 0 diagnostics on the six shapes; ctl-literal-y W211 at 1:17.
- Base server, built from this worktree with the product patch reversed (probe-lsp-base-c15ee09e0.txt): W211 at
  1:18 on all six shapes, and on the control. The probe calls this binary STALE only because the patch was
  re-applied after it was copied.

## KCS, gates, PR (2026-12-09)

- `docs/kcs/codes/kcs-diagnostic-w211-variable-set-not-used.md` gains "An element read under a computed key". Example checked: `repros/kcs-computed.tcl` no W211 on the fix (`tcl-fix-2268-debug`), `2:9 W211 seen(x)` on base (`tcl-ci-base-2415`, c15ee09e0); `repros/kcs-literal.tcl` keeps `2:9 W211` on the fix.
- `make rust-check` exit=0, `make prep-pr` exit=0 (`gates.txt`).
- Commit 59afeaf09 on c15ee09e0 (origin/rust unchanged); PR #2879 (claude/group7-2268), subscribed. Corpus running.

## Corpus on 59afeaf09: regression found (2026-12-09)

`corpus-59afeaf09.txt`: 20 files differ in `tcl diag`, 1 in `tcl opt`.

- **Intended.** These false diagnostics go away, mostly ones that named a mangled element:
  - W211 on `state(directory)` and `state(file)` in mime/mbot/mbox.tcl;
  - W210 on `toc(k)` (doctools2toc/structure.tcl), `define(field)` (practcl metaclass.tcl), `coro_queue(coroname)` (tool), `prefix(handle)` (yaml.tcl) and `fieldTag` (winFCmd.test 9.0.5 and 9.1.0).
- **Regression.** An existence check under a computed key now draws W210 on the array:
  - `[info exists multi($opt)]` (cmdline.tcl:800, 824) and `![info exists T($term)]` (docstrip_util.tcl:421);
  - `[info exists ncc($cl,$sym)]` (me_cpucore.tcl:611);
  - `info exists msubs($i)` (yaml rb.test and yaml.test: W210 moved from the guarded value read to the check);
  - `symbol($sym)` (pt_peg_from_peg.tcl) and `names($name)` (sak.tcl), whose W210 name changed to the array.

  Why: the computed-key read names the array `a`, but `is_existence_query_word` and `query_observes_name` match the query word (`a($k)`) only by exact spelling. Repros: `repros/regression` (`w1`, `v6` and others; `w3` shows the scalar `while {[info exists x]}` W210 that exists on base too).
- **Spelling change on dynamic names.** `[set R$i]` was spelled `Ri` and is now `R${i}` (md5.tcl); `[subst $ctx](mech)` changed the same way (saslclient.tcl). Both are false positives on base as well, but the PR claimed these names were unchanged.
- **opt.** simulation/random.tcl differs only inside a top-level `if {0} {…}` (line 511): base empties the dead `if`'s branches, the fix deletes the dead `if`. No behaviour change.

Fix in progress on g7-2268 as a follow-up commit (no force-push):
- `ir_helpers::computed_key_array(name)`;
- `is_existence_query_word` and `query_observes_name` accept a computed-key query for its array;
- `scan_var_read_role_names` keeps the token-text spelling except for a computed-key element;
- CLI test `a_computed_key_existence_check_is_no_read_before_set`.

## Follow-up (2026-12-09, uncommitted on g7-2268 while suites run)

Product changes: `ir_helpers::computed_key_array`, used by `variable_read_effects_from_commands`, `is_existence_query_word` and `var_refs::query_observes_name`. `scan_var_read_role_names` keeps the token-text spelling and reads the array only for a word whose key alone substitutes (`ScannedWord { text, spelt, braced }`).

Red/green through the CLI: `cargo test -p tcl-cli --test value_transfers_cli a_computed_key_existence_check` with the compiler changes stashed (PR head 59afeaf09 product) fails at value_transfers_cli.rs:2386 ("an existence check reads nothing unset", red-followup.log). With them, every existence check passes. The first run's control (`if {$k eq "m"} {set a(m) 1}; puts $a($k)` with `p m`) was wrong: the analyser proves `k` is `m` and base reports nothing there either. The control is now `proc p {k} { puts $a($k) }`, which keeps W210 on base, 59afeaf09 and the follow-up.

Probes with the follow-up debug build against base c15ee09e0 (`tcl diag`):
- Fixed: repros w4, w5, v6; docstrip_util.tcl, me_cpucore.tcl, md5.tcl (old `Ri` spelling back) and yaml rb.test now match base; sak.tcl and pt_peg_from_peg.tcl lose their W210.
- Remaining: `while {[info exists multi($opt)]} {break}` (repro w1, w6) and cmdline.tcl:800 still draw W210 'multi'. The `while` there is lowered as `barrier frozen while (cmd-subst condition)`, and no existence exemption looks inside a barrier. The scalar form (`barrier/scalar.tcl`, `barrier/scalar-cond.tcl`) already draws W210 on base, so it is the same gap, recorded as finding C198 for the W210 existence harvest owner (group 6). The CLI test now uses `foreach j {1} {if {[info exists a($k)]} {break}}` for the loop case (no barrier).

## Corpus of 6d853fe94 and test follow-up 2843287f7 (2026-12-09)

- Corpus (`corpus-2268b/`, ci builds c15ee09e0 vs 6d853fe94, 2118 files): diag 9 differ, opt 1 differ.
  - 8 files lose a false W210/W211 on a computed-key `info exists`: tool/build/coroutine.tcl:34, tool/tool.tcl:1704, yaml/yaml.tcl:887, sak.tcl:836, doctools2toc/structure.tcl:165, pt/pt_peg_from_peg.tcl:242, practcl/build/class/metaclass.tcl:4 (W210), examples/mime/mbot/mbox.tcl:102,106 (W211).
  - cmdline/cmdline.tcl:800 gains W210 `multi` (frozen while barrier, C198). Base does not report it there; the scalar form draws it on base (`barrier/scalar.tcl`).
  - simulation/random.tcl opt: inside `if {0}`, O107 removes whole `if {[info exists count($v)]}` instead of leaving empty shells (77 -> 72 rewrites), as base already does for scalars; `barrier/unreachable-if.tcl` behaviour-identical on 8.4.20-9.1.0.
- Base miscompile in the same frozen-while shape: `barrier/array-miscompile.*`, `barrier/test-host-while.*` (base W211 + O126 deletes the store; rewrite prints nothing / `no` where tclsh prints `yes`).
- 2843287f7 adds the while host to `a_computed_key_or_whole_array_read_uses_every_element` (test only). tcl-cli 355 passed, rust-check 0, prep-pr 0 (`suites-2843287f7.txt`).
- Corpus comment: https://github.com/bitwisecook/tcl-lsp/pull/2879#issuecomment-7550790318 ; body updated; `@codex review` requested on 2843287f7.

## Codex review of 2843287f7: two P2 findings, both confirmed regressions (2026-12-09)

- 4856486580 (var_refs.rs:468): `info exists a($a)` (also `a(${a})`, `a([set a])`) drew no W210 on 6d853fe94/2843287f7; base reports W210 `a`; tclsh raises `can't read "a"`. Fix: `ir_helpers::existence_query_key_array` (computed key whose own substitutions, by `var_refs::vars_in_word`, read no variable of the array's name), used by `query_observes_name` and `is_existence_query_word`.
- 4856486568 (var_refs.rs:958): braced `[info exists {a($k)}]` was widened to a whole-array read and dropped W211 for `a(x)`; base keeps it. Fix: `scan_var_read_role_names` widens only a word that is not brace-quoted.
- Repros and per-binary results: `codex-2843287f7/repro.txt`. Red (product reverted, tests kept): `codex-2843287f7/red-2268-cx.log` (both CLI tests fail: 2569 key-reads-`a` W210, 2507 braced W211). Green: `green-2268-cx.log`.
- `tcl opt` keeps `set a(x) 1` under a braced key on base and with the fix (conservative); the test checks W211 and behaviour there, and the drop only for the literal `a(y)` control.
- Branch also merges rust ca1ec9840 (ec133881f) and b06453a43 (6739ab767): end-of-file test conflicts with #2413's and #2415's tests, both kept.
