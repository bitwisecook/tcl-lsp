# Chunk 03 validation (2.2.8): #2952/C217 (PR #3047) and #2327 (PR #3053)

Binary: `/home/user/rc/target/debug/tcl`, mtime 2026-12-16 20:28:39 UTC, `/home/user/rc` detached at `c9321c7312` (not touched).
Tcl: `~/.local/bin/tclsh8.4 8.5 8.6 9.0 9.1`. Profiles: readability, standard, full, aggressive, default (default == full on all fixtures; O125/O126/O109 only fire on full/aggressive/default).
Compared per cell: stdout, stderr, exit status (original vs rewritten, same file name, same cwd layout). `run.py` regenerates `fx/` and `results.json`; scratch under `/tmp/claude-0/s/252694261972/scratchpad/v03`.

## Verdicts

| item | verdict |
|---|---|
| #2952 optimiser half (C217, #3047) | PASS (one conservative missed optimisation) |
| #2327 (#3053) | FAIL (new/remaining miscompiles in the same class) |

## Chunk replays rerun from scratch copies
- 2952: `replay.sh` x `computed-{name,array,return}.tcl` = 75 rewrites, 0 changed (claim 75/75 confirmed). No O126 fired on any of them.
- 2327: `replay.sh` x 4 fixtures = 100 rewrites, 0 changed (claim confirmed).
- Diagnostics: `tcl_probe.py diag --tcl-bin rc/tcl --require-fresh --show-suppressed` on tcl8.4 and tcl9.1 over all 2952 fixtures: no W211; only W212 (20), plus W220 only on genuinely dead controls. Freshness caveat: `--require-fresh` compares the tcl-lsp checkout's sources (newest 12:47) with the rc binary, so "not stale" says nothing about rc's source. I relied on the rc HEAD `c9321c7312` and the binary mtime (after the merges) instead.

## #2952: 30 fixtures (`fx/2952`), 750 cells, 750 match
Covers incr/append/lappend/lset and dict incr|set|lappend|append on `$name` and `${name}(k)`, name equal to / different from a literal local, `global` (plain and `::g`), `upvar 0` alias, `upvar 1 $name` callee, top-level scalar and array. No O126/O109 deleted a live store in any of them. Controls: `control-overwritten-no-computed`, `control-computed-in-other-proc`, `control-array-dead-store` remove the dead store (O109, plus O126 on aggressive) as expected.

Missed optimisation (safe, conservative): in a proc that contains any computed RMW, an overwritten-unread store is no longer removed.
`proc p {name} { set n 40; set n 2; incr $name; return $n }` keeps `set n 40` (also when `incr $name` comes first). Cells: `control-overwritten-literal`, `control-computed-before-store` x 3 profiles x 5 releases. Plain `proc q {} {set n 40; set n 2; return $n}` still drops it.

## #2327: 33 fixtures (`fx/2327`), 825 cells, 678 match, 147 mismatches
Passing: switch subject `[incr x]` / `[expr {[incr x]+0}]`, `-regexp` arm write, `-matchvar`, `for` body and `for` start, `catch` in `if` condition, `if`/`elseif` condition with `incr`, `[expr {[set x ..]}]` in a condition, nested-arm inner-use, and the 4 chunk witnesses.
Legal controls: 6 of 7 sink (O125) on all 5 releases (plain if, other-var write in arm, switch, switch -regexp, loop writing another var, catch writing another var).
Missed: `control-sink-cond-other-var` (`set y 0; if {[incr y] > 0 && $c} {..x..}`) is not sunk. Safe.

### Mismatch table (all four profiles full/aggressive/default; readability/standard unaffected; every Tcl release unless noted)
Common shape: `proc p {c} {set x [expr {$c*2}]; if {$c} {<W>; puts "x=$x"} else {puts none}}; p 1` (tclsh prints the W value; rewritten prints `x=2` because `set x` is re-emitted after W).

| fixture | W (write before the use) | tclsh | rewritten | releases |
|---|---|---|---|---|
| while-body-write | `set i 0; while {$i<1} {incr i; set x 99}` | x=99 | x=2 | 8.4-9.1 |
| while-cond-write | `while {[incr x]<5} {incr i}` | x=5 i=2 | x=2 i=4 | 8.4-9.1 |
| foreach-body-write | `foreach v {a b} {set x $v}` | x=b | x=2 | 8.4-9.1 |
| catch-body-write | `catch {set x 77}` | x=77 | x=2 | 8.4-9.1 |
| catch-error-after-write | `catch {set x 5; error boom} m` | x=5 boom | x=2 boom | 8.4-9.1 |
| expr-cmd-in-arm | `expr {[incr x] > 0}` | x=3 | x=2 | 8.4-9.1 |
| try-body-write | `try {set x 31} finally {}` | x=31 | x=2 | 8.6-9.1 |
| try-handler-write | `try {error boom} on error {} {set x 32}` | x=32 | x=2 | 8.6-9.1 |
| try-finally-write | `try {} finally {set x 33}` | x=33 | x=2 | 8.6-9.1 |
| switch-nested-arm-write | `switch -- $d {p {set x 11} default {}}` in outer arm `a`, then use | `a p` x=11 | x=0 | 8.4-9.1 |
| switch-regexp-nested-write | same with `-regexp` | `ab pq` x=22 | x=0 | 8.4-9.1 |

### Minimal repros (`tcl opt --profile full --dialect tcl9.1`)
```tcl
proc p {c} {set x [expr {$c*2}]; if {$c} {catch {set x 77}; puts $x} else {puts none}}
p 1   ;# tclsh 77, optimised 2
proc q {c d} {set x [expr {$c == "q"}]; switch -- $c {a {switch -- $d {p {set x 11} default {}}; puts $x} default {puts none}}}
q a p ;# tclsh 11, optimised 0
```

### Cause (from reading rc `rust/tcl-compiler/src/optimiser/code_sinking.rs`)
`find_deepest_targets` only checks earlier statements with the non-recursive `stmt_defined_vars`, so a write nested in a `while`/`foreach`/`catch`/`try` body, in an inner switch arm, or in a command substitution of a bare `expr` word is invisible when it is not also a read of `x`. `script_redefines_sink_read` recurses, but guards only the sunk RHS, not the sunk variable. Whether these predate #3053 was not checked (no base build). The PR text lists "earlier in the target body" and "nested arm", which these cases fall under.

## Other observation
O125 sinks a store whose RHS can raise (`set x [expr {$c*2}]` with non-numeric `$c`) into an arm, so the error moves from before the `switch` to inside the arm (seen on an earlier fixture version, since changed). Outside the #2327 scope.
