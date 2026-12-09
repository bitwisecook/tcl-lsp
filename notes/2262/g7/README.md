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

## Corpus differences (complete, 2118 files; ci-profile base 79857da25+rust vs 27bbc9d1b)

`corpus.py bin/tcl-ci-base-2262 bin/tcl-ci-fix-2262` over tmp/tcl{8.4.20,8.5.19,8.6.18,9.0.5,9.1.0}/tests and tmp/tcllib-2.0, `tcl diag --json` and `tcl opt --profile full`. Nine files differ (8 diag, 1 opt); each was reduced and checked:

| file | difference | verdict |
|---|---|---|
| tcllib math/geometry.tcl | 12 W210 removed (lines 423 473 507 862 1109) | false positives fixed: `foreach {Bx By} [lassign $polyline Ax Ay]` binds Ax/Ay in the list word (#2262's class) |
| tcllib math/geometry_ext.tcl | 18 W210 removed (507 645 729 813 932 933 966) | same: nested `lassign` in foreach list words |
| tcllib pt/pt_peg_from_peg.tcl | W210 `startexpr` removed (249) | same: `foreach def [lsort ... [lassign $args startexpr]]` |
| tcllib page/util_norm_peg.tcl | W210 `n` removed (102) | `$q query tree ... over n {...}`: computed head now records its caller-frame barrier like any statement word |
| tcllib nettool/nettool.tcl | W210 `result` column 10 -> 3 (1235) | parity: the statement form `set l [dump]; foreach {iface info} $l {...}` reports column 3 on both binaries (nettool-stmt.tcl) |
| tcllib page/compiler_peg_mecpu.tcl | O119 lassign packing of `set count 0; set runs 0; set hasdead 1` no longer offered | parity: with `set l [$g nodes]` as a statement neither binary packs (o119-stmt.tcl vs o119-foreach.tcl); the computed-head barrier now applies to the list word |
| tcllib transfer/tqueue.tcl | W210 `code`, `command`, `res` removed (157-158) | parity: `foreach {type ref o} [$queue get] break` has a computed head; written `set l [$queue get]; foreach ... $l break` neither binary reports them (tqueue-stmt.tcl) |
| tcllib struct/graphops.tcl | W210 `BFSGraph`/`BFSTree` moved from the loop body (1895, 1897) to the returns (1904, 1906) | parity: `set l [$G nodes -adj $v]; foreach x $l` reports 1904/1906 on both binaries (graphops-stmt.tcl) |
| tcllib fumagic/filetypes.tcl | base `diag` timed out at 300 s under 4-way CPU contention | noise: rerun alone, base 364 s, fix 253 s, both exit 1, `diag --json` output byte-identical (1659976 bytes) |

No new diagnostic was added and no rewrite was added anywhere.

## Merge and closure (2026-12-09)

```
$ gh api -X PUT repos/bitwisecook/tcl-lsp/pulls/2808/merge -f merge_method=merge -f sha=27bbc9d1bf98a7c60868594f3a7f233ba7dabb26 --jq '{merged, sha, message}'
{"merged":true,"message":"Pull Request successfully merged","sha":"248d78d25f0ab788af50c536df9bca121fcb5ae0"}
$ git fetch -q origin rust && git merge-base --is-ancestor 248d78d25f0ab788af50c536df9bca121fcb5ae0 origin/rust && echo ancestor-ok
ancestor-ok
$ gh api repos/bitwisecook/tcl-lsp/issues/2262 --jq '{state, state_reason, closed_at}'
{"closed_at":"2026-12-09T02:54:33Z","state":"closed","state_reason":"completed"}
```

Before merging, the exact head 27bbc9d1b had 32 successful and 17 skipped checks, mergeable_state `clean`, and no review findings.
