# O100 caller-scan hunt (tcl opt --profile full)
Common callee: `proc p {a} {if {$a} {return 1}; return 2}` plus `puts [p 0]` at top level (8.6.18 and 9.0.5 identical results).
Original always prints `1 / expected boolean value but got "maybe" / 2` (or the bgerror variant); the rewrite seeds a=0.

## #2134 nested callers (files t*.tcl, run: python3 ../bin/optdiff.py --releases 8.6,9.0 FILE)
| file | shape | orig | rewrite | codes | verdict |
|---|---|---|---|---|---|
| t01_catch | `catch {puts [p maybe]} m` | 1/err/2 | `2 0 "" 2` | O103 O112 | DIFF |
| t02_catch_script | `catch {puts "x[p maybe]"}` | 1/err/2 | x2 0 "" 2 | O103 O112 | DIFF |
| t07_after0 | `after 0 {puts "r=[p maybe]"}` | 2 + bgerror | r=2 / 2 | O103 O112 | DIFF |
| t10_eval | `catch {eval {puts "r=[p maybe]"}}` | 1/err/2 | r=2 0 "" 2 | O112 | DIFF |
| t13_expand | `set l {p maybe}; catch {{*}$l}` | 1/err/2 | 0 2 2 | O112 | DIFF |
| t16_inscope | `catch {namespace inscope :: p maybe}` | 1/err/2 | 0 2 2 | O112 | DIFF |
| t17_apply | `catch {apply {{} {p maybe}}}` | 1/err/2 | 0 2 2 | O112 | DIFF |
| t18_trace | `trace add variable ::v write {apply {args {catch {p maybe}}}}` | 1/err/2 | 0 2 2 | O103 O112 | DIFF |
| t19_afteridle | `after idle {catch {p maybe}}` | 1/err/2 | 0 2 2 | O103 O112 | DIFF |
| t23_expr | `catch {expr {[p maybe]+1}}` | 1/err/2 | 0 3 2 | O103 O112 | DIFF |
| t25_catch_nested_cmdsub | `catch {set z [p maybe]}` | 1/err/2 | 0 2 2 | O103 O112 | DIFF |
| t26_if_cond | `if {[catch {p maybe}]} {puts bad}` | bad/2 | 2 (bad lost) | O101 O103 O107 | DIFF |
| t27_catch_nested_in_if | `catch {if {1} {puts [p maybe]}}` | 1/err/2 | 2 0 "" 2 | O103 O112 | DIFF |
| t28_catch_quoted | `catch {puts "[p maybe]"}` | 1/err/2 | 2 0 "" 2 | O103 O112 | DIFF |
| t03_if, t04_foreach, t05_while, t06_switch, t08_uplevel, t09_nsevalx, t11_try | nested `[p maybe]` in if/foreach/while/switch/uplevel #0/namespace eval/try body | error | same error | O103/O112 on other sites | MATCH (control; caller seen, not seeded wrongly) |
| t12_dispatch, t14_list, t21_strmap | `$cmd maybe`, `eval [list p maybe]`, string-map-built script | same | same | none | MATCH |
| t15_interp_alias | `interp alias {} q {} p; q maybe` | same | same | O103 | MATCH |
| t20_infocmds | `foreach c [info commands p*] {$c maybe}` | same | same | none | MATCH |
| t24_catch_cmd | statement-level `catch {p maybe}` | same | same | O103 | MATCH |
| t22_default | call in proc default value | n/a: Tcl does not evaluate defaults, program invalid | same error | | MATCH (not meaningful) |

## #2522 library files (main_*.tcl does `source [lindex $argv 0]` then calls; opt file is `*-opt.tcl`)
| file | main | shape | orig | rewrite | codes | verdict |
|---|---|---|---|---|---|---|
| l01_mutual | main_mutual | up/relay, `relay [expr {$n-1}]` non-literal | done / err | same | none | MATCH (non-literal arg, nothing seeded) |
| l01b_mutual_gate | main_relay1 (`relay 1`) | `up {n} {if {$n} {return nonzero}; relay 0}` / `relay {n} {up $n}` | `0 nonzero` | `1 "too many nested evaluations"`; relay body became `up 0` | O100 | DIFF |
| l04_mutual_ret | main_up_hello (`relay hello`) | same cycle, `return [string length $n]` | err | relay hello: infinite recursion error (different message) | O100 | DIFF (same cause as l01b) |
| l02_cycle3 | main_cycle3 (`c 1`) | a->b->c->a, each with literal `0` hop; `c` gates on `$n` | `0 c-nonzero` | `1 too many nested evaluations`; c body folded to `a 0` | O112 | DIFF |
| l03_ab | main_ab (`a maybe`) | `proc a {x} {if {$x} ...}` / `proc b {} {a 0}`, nothing calls b | `1 expected boolean...` | `0 no`, a body folded | O112 | DIFF |

## Likely recording gaps (from observed behaviour, not proven by reading every path)
- t01/t02/t10/t25/t27/t28/t23: bodies of `catch`/`eval` (and `after`) reached as braced literal words are not re-scanned for `[..]` in nested words/expr unless the body is lowered to CFG as a statement; `record_call_site_evidence` only sees statement-level commands plus `lifted_calls_with_surface` on the outer statement's own words.
- t26: `catch` inside an `if` condition expression is not lowered, so its body script is never recorded.
- t13/t16/t17/t18/t19/t07: `{*}$list`, `namespace inscope`, `apply` lambda body, `trace add` script, `after idle`/`after 0` script are not recorded by `record_invocation`/`record_indirect_callers`.
- l01b/l02/l03: library entry procs are not treated as externally callable; `scan_cfg_callers` counts calls from inside a cycle (or from an uncalled proc) as the complete caller set (direct self-recursion is excluded, mutual/other callers are not).
