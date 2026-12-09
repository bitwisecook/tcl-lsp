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
