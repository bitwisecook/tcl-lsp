# #2262 — group 7 replay on current rust (2026-12-08)

Owner: group 7 agent (session claude/cool-gauss-erld7c). Product branch `claude/g7-2262` off `origin/rust` 79857da25.

## Archived draft review

`de1af080a` (notes/2262/local-commit.patch) was based on 559c1d2a7. Its scope was right (cfg_builder foreach
dispatch dropped the list-word defs/reads), but on current rust the same three control dispatches (catch, try,
switch, return) all go through `CfgBuilder::push_embedded_control_effects`. The draft introduced a second helper;
the replay instead routes the foreach dispatch through the existing helper, which also records the caller-frame
barrier and alias observation for the list words like every other control word. Its CLI test is reused, plus a
top-level case.

## Baseline (fresh debug build of origin/rust 79857da25)

```
python3 pair.py --tcl bin/tcl-base-79857da2 *.tcl   # baseline-79857da2.txt
```
23 DIFF rows: increment, pairs, toplevel, body-read on 8.4–9.1 and lmap on 8.6–9.1 print the stale value after
`tcl opt --profile full` (e.g. increment: original `2`, rewrite `1`; pairs `3` vs `1`; body-read last line `3` vs `1`).
unbind and literal agree. CLI:

```
$ tcl-base-79857da2 opt increment.tcl --profile full --dialect tcl8.6
proc p {} { set n 1; foreach v [incr n] {}; puts 1 }
# O102  Forward literal load of 'n' from its single reaching definition
```

Extra control found during replay: `set n 1; foreach v [set n 5] {}; puts $n` — original prints 5, baseline
rewrite `puts 1` (ctl-set-overwrite.tcl).

## Regression first

`cargo test -p tcl-cli --test value_transfers_cli opt_preserves_variable_effects_of_foreach_list_words` failed
before the fix:
```
assertion `left == right` failed: tclsh8.4:
proc p {} { set n 1; foreach v [incr n] {}; puts $n }
---
proc p {} { set n 1; foreach v [incr n] {}; puts 1 }
  left: Some((true, "2\n"))
 right: Some((true, "1\n"))
```
and passes after it (47 s).

## Fixed build

`python3 pair.py --tcl bin/tcl-2262 --show *.tcl` (fixed.txt): 35/35 SAME on 8.4, 8.5, 8.6, 9.0, 9.1 for stdout,
stderr, exit status and sourced return code/result. ctl-set-overwrite now drops only the dead `set n 1` and keeps
`puts $n` (prints 5). Folding controls unchanged: literal list `{a b}` still folds `puts 1`; `[list $n]` still
forwards.

SCCP witness (`tcl explore --show sccp`, `proc p {} {set n 1; foreach v [incr n] {}; return $n}`):
baseline has no `n#2`; fixed gives `n#2 = overdefined`. Not `const(2)`: no host evaluates a nested write's exact
value yet (`puts [incr n]`, `switch -- [incr n]`, `if {[incr n]}` and `while` conditions all give
`n#2 = overdefined` on the same build). Precision only; tracked with #2263's ordered-word owner.

## Gates and PR

- `cargo test -p tcl-compiler`: 10521 passed, 0 failed, 6 ignored (69 targets).
- `cargo test -p tcl-cli`: 349 passed, 0 failed.
- `make rust-check`: exit 0 (the VSIX stale-source contract's fixture errors are expected; it reports "passed").
- `make prep-pr`: exit 0, no formatting or codegen changes; re-run after rebasing on ad097fb36 (#2795, codegen and
  tcl-vm only): exit 0.
- Commit 27bbc9d1b, branch `claude/group7-2262`, PR https://github.com/bitwisecook/tcl-lsp/pull/2808.
