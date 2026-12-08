# #2584 — group 14

Owner: group 14 agent (session claude/admiring-planck-pnf3j2). Branch `claude/group14-2584` from rust 79857da2.

## Remaining gap after #2591

The audit reopened the issue because the exact source still drew a class lens on the `$n` word. The issue's
expected result says there must be no class lens on `$n`. References at that position correctly answer for
the loop variable `n`, so the lens and its navigation disagreed.

## Baseline (fresh debug server built from 79857da2, mtime 2026-12-08T21:05:43Z)

Positions are LSP 0-based.

```
python3 .claude/skills/tcl-probe/tcl_probe.py lsp code-lens exact.tcl --require-fresh
status   LENS_REFS_DISAGREE
FILE   START0  END0  TEXT            UNRESOLVED      RESOLVED        COUNT  REFS(excl decl)  AGREE
t.tcl  1:21    1:23  '$n'            '0 references'  '0 references'  0      1                NO
t.tcl  2:15    2:27  'StartBrowser'  '0 references'  '0 references'  0      0                yes

python3 .claude/skills/tcl-probe/tcl_probe.py lsp references exact.tcl 1 22 --require-fresh
position line0:col0 1:22 (0-based, given; 1-based 2:23) on 'n'
t.tcl  0:8     0:9   decl  'n'
t.tcl  1:21    1:23        '$n'
```

With a call (`call-control.tcl`, using the reporter's uppercase method), the same `$n` lens read `1 reference`.

## Oracle

tclsh 8.6.18 and 9.0.5 both print `0` for the e2e source (`foreach n {A B C} { oo::class create $n { method
start {} { return 0 } } }; set a [A new]; puts [$a start]`).

## Regression (red first)

`cargo test -p tcl-lsp-server --test e2e substituted_class_name_has_no_class_lens_2584` failed on the
unchanged base with lens lines `[1, 2]` against the expected `[2]` (see red-e2e.log).

## Fix

`tcl-lsp-core/src/code_lens.rs`: a class whose name word is substituted keeps its registration (`A new` still
resolves) and its literal member lenses, but gets no class lens at the substituted word. The unit test that
asserted the old class lens now asserts the single method lens.

## After (fresh server, mtime 2026-12-08T21:12:32Z)

See after-probe.txt. Exact source: one lens, `StartBrowser` at 2:15, status OK. References at 1:22 still answer
for the loop variable. Literal class control keeps its class lens (`1 reference`, agrees). A command-substituted
class name inside a proc keeps no class lens.
