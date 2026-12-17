#!/usr/bin/env python3
"""Generates fx/*.tcl for the #3080 validation. Each fixture: (name, min_release, source)."""
import os
HERE = os.path.dirname(os.path.abspath(__file__))
F = []
def add(name, src, minv="8.4"): F.append((name, minv, src.strip() + "\n"))

# ---- reads hidden in switch arms: fall-through / modes
for mode in ["exact", "glob", "regexp"]:
    pat = {"exact": ("a", "b", "c"), "glob": ("a*", "b*", "c*"), "regexp": ("^a", "^b", "^c")}[mode]
    ins = {"exact": ["a", "b", "c", "zz"], "glob": ["a1", "b1", "c1", "zz"], "regexp": ["a1", "b1", "c1", "zz"]}[mode]
    calls = "\n".join("p %s" % i for i in ins)
    add("sw_%s_fall_default_lappend" % mode, f"""
proc p {{y}} {{set r 0; switch -{mode} -- $y {{{pat[0]} - {pat[1]} {{set r AB}} {pat[2]} {{set r C}} default {{lappend r d}}}}; puts $r}}
{calls}""")
    add("sw_%s_fall_default_incr" % mode, f"""
proc p {{y}} {{set r 0; switch -{mode} -- $y {{{pat[0]} - {pat[1]} {{set r 5}} default {{incr r 3}}}}; puts $r}}
{calls}""")
    add("sw_%s_fall_default_append" % mode, f"""
proc p {{y}} {{set r 0; switch -{mode} -- $y {{{pat[0]} - {pat[1]} {{set r AB}} default {{append r d}}}}; puts $r}}
{calls}""")
    add("sw_%s_nocase" % mode, minv="8.5", src=f"""
proc p {{y}} {{set r 0; switch -{mode} -nocase -- $y {{{pat[0]} - {pat[1]} {{set r AB}} default {{lappend r d}}}}; puts $r}}
p {ins[0].upper()}
p {ins[1].upper()}
p ZZ""")
    add("sw_%s_listform" % mode, f"""
proc p {{y}} {{set r 0; switch -{mode} -- $y {pat[0]} - {pat[1]} {{set r AB}} default {{lappend r d}}; puts $r}}
{calls}""")
    add("sw_%s_listform_nodd_84" % mode, f"""
proc p {{y}} {{set r 0; switch -{mode} $y {pat[0]} - {pat[1]} {{set r AB}} default {{lappend r d}}; puts $r}}
{calls}""")
    add("sw_%s_default_read_cmdsub" % mode, f"""
proc p {{y}} {{set r 0; switch -{mode} -- $y {{{pat[0]} - {pat[1]} {{set r AB}} default {{puts "got [set r]"}}}}; puts $r}}
{calls}""")

add("sw_chain_4dash", """
proc p {y} {set r 0; switch -- $y {a - b - c - d {set r X} default {lappend r d}}; puts $r}
p a
p c
p d
p e""")
add("sw_chain_dash_into_default", """
proc p {y} {set r 0; switch -- $y {a - default {set r X} b {set r B}}; puts $r}
p a
p b
p c""")
add("sw_dash_then_default_reads", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} c - default {incr r 7}}; puts $r}
p a
p b
p c
p d""")
add("sw_dash_before_default_last", """
proc p {y} {set r 0; switch -- $y {a {set r A} b - default {append r Q}}; puts $r}
p a
p b
p z""")
add("sw_dash_middle_read", """
proc p {y} {set r 0; switch -- $y {a {set r A} b - c {lappend r bc} d {set r D}}; puts $r}
p a
p b
p c
p d
p e""")
add("sw_nested_in_arm", """
proc p {x y} {set r 0; switch -- $x {a - b {switch -- $y {1 - 2 {set r 12} default {lappend r in}}} default {set r D}}; puts $r}
p a 1
p a 3
p b 2
p c 1""")
add("sw_nested_read_outer_default", """
proc p {x y} {set r 0; switch -- $x {a {switch -- $y {1 {set r 1} default {set r 2}}} default {incr r 9}}; puts $r}
p a 1
p a 3
p q 1""")
add("sw_nested_deep_3", """
proc p {x y z} {set r 0; switch -- $x {a - b {switch -- $y {c - d {switch -- $z {e {set r E} default {lappend r deep}}} default {set r Y}}} default {set r X}}; puts $r}
p a c e
p a c f
p b d f
p a z z
p z z z""")
add("sw_in_if_body", """
proc p {c y} {set r 0; if {$c} {switch -- $y {a - b {set r AB} default {lappend r d}}}; puts $r}
p 1 a
p 1 z
p 0 a""")
add("sw_in_else_body", """
proc p {c y} {set r 0; if {$c} {set r C} else {switch -- $y {a - b {set r AB} default {lappend r d}}}; puts $r}
p 1 a
p 0 a
p 0 z""")
add("sw_in_while", """
proc p {n} {set r 0; set i 0; while {$i < $n} {switch -- $i {0 - 1 {set r Z} default {append r +}}; incr i}; puts $r}
p 1
p 3
p 6""")
add("sw_in_for_loop", """
proc p {n} {set r 0; for {set i 0} {$i < $n} {incr i} {switch -- [expr {$i % 3}] {0 - 1 {set r A} default {lappend r $i}}}; puts $r}
p 1
p 3
p 5""")
add("sw_in_foreach", """
proc p {l} {set r 0; foreach e $l {switch -- $e {a - b {set r AB} default {append r $e}}}; puts $r}
p {a b c}
p {c d}
p {c a}""")
add("sw_read_after_loop_store_before", """
proc p {l} {set r init; foreach e $l {switch -- $e {a - b {set r AB} default {lappend r $e}}}; puts $r}
p {x}
p {a x}
p {x a}""")
add("sw_info_exists", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {if {[info exists r]} {puts yes}}}; puts $r}
p a
p z""")
add("sw_info_exists_unset", """
proc p {y} {set r 0; switch -- $y {a - b {unset r} default {puts [info exists r]}}; puts [info exists r]}
p a
p z""")
add("sw_bracket_read", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {puts [string length $r]}}; puts $r}
p a
p z""")
add("sw_bracket_read_nested_cmd", """
proc p {y} {set r 5; switch -- $y {a - b {set r 9} default {set s [expr {$r + [string length $r]}]; puts $s}}; puts done}
p a
p z""")
add("sw_upvar0", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {upvar 0 r alias; lappend alias u}}; puts $r}
p a
p z""")
add("sw_upvar0_incr", """
proc p {y} {set r 10; switch -- $y {a - b {set r 1} default {upvar 0 r al; incr al 5}}; puts $r}
p a
p z""")
add("sw_uplevel_read", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {uplevel 0 {lappend r up}}}; puts $r}
p a
p z""")
add("sw_subst_read", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {puts [subst {v=$r}]}}; puts end}
p a
p z""")
add("sw_eval_read", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {eval {puts $r}}}; puts end}
p a
p z""")
add("sw_string_map_read", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {puts [string map {0 zero} $r]}}; puts end}
p a
p z""")
add("sw_read_in_arm_pattern_arm_nobrace", """
proc p {y} {set r 0; switch -- $y a - b {set r AB} default {lappend r d}; puts $r}
p a
p z""")
add("sw_arm_body_quoted", """
proc p {y} {set r 0; switch -- $y {a - b "set r AB" default "incr r 4"}; puts $r}
p a
p z""")
add("sw_arm_body_var", """
proc p {y} {set r 0; set body {incr r 4}; switch -- $y [list a - b {set r AB} default $body]; puts $r}
p a
p z""")
add("sw_subject_cmdsub", """
proc p {y} {set r 0; switch -- [string tolower $y] {a - b {set r AB} default {lappend r d}}; puts $r}
p A
p Z""")
add("sw_subject_dash_value", """
proc p {y} {set r 0; switch -- $y {-x - -y {set r XY} default {lappend r d}}; puts $r}
p -x
p -y
p -z""")
add("sw_subject_dash_value_noopts", """
proc p {y} {set r 0; catch {switch $y {a {set r A} default {incr r 3}}} m; puts "$m / $r"}
p -x
p a
p b""")
add("sw_exact_dash_subject_nodd", """
proc p {y} {set r 0; switch -exact $y {a {set r A} default {incr r 3}}; puts $r}
p a
p b""")
add("sw_84_nodd_incr", """
proc p {y} {set r 0; switch $y {a {set r A} default {incr r 3}}}
puts [p a]
puts [p b]""")
add("sw_84_nodd_incr_catch", """
proc p {y} {set r 0; switch $y {a {set r A} default {incr r 3}}}
puts [catch {p a} m]:$m
puts [catch {p b} m]:$m""")
add("sw_84_nodd_fall_incr", """
proc p {y} {set r 0; switch $y {a - b {set r AB} default {incr r 3}}; set r}
puts [p a]
puts [p b]
puts [p c]""")
add("sw_84_nodd_glob_append", """
proc p {y} {set r 0; switch -glob $y {a* - b* {set r AB} default {append r z}}; set r}
puts [p ax]
puts [p bx]
puts [p c]""")
add("sw_84_nodd_lappend_return", """
proc p {y} {set r 0; switch $y {a {set r A} default {lappend r d}}; return $r}
puts [p a]
puts [p b]""")
add("sw_84_nodd_set_read_returned", """
proc p {y} {set r 0; switch $y {a {set r A} default {set r}}}
puts [p a]
puts [p b]""")
add("sw_arm_returns_value", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {return $r}}; return end}
puts [p a]
puts [p z]""")
add("sw_arm_error_read", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {error "bad $r"}}; puts $r}
puts [catch {p a} m]:$m
puts [catch {p z} m]:$m""")
add("sw_two_stores_before", """
proc p {y} {set r 0; set r 1; switch -- $y {a - b {set r AB} default {incr r 3}}; puts $r}
p a
p z""")
add("sw_store_in_branch_before", """
proc p {c y} {if {$c} {set r 1} else {set r 2}; switch -- $y {a - b {set r AB} default {incr r 3}}; puts $r}
p 1 a
p 1 z
p 0 z""")
add("sw_multi_vars", """
proc p {y} {set r 0; set s 0; switch -- $y {a - b {set r AB} c - d {set s CD} default {lappend r $s}}; puts "$r $s"}
p a
p c
p z""")
add("sw_both_vars_read_via_fall", """
proc p {y} {set r 0; set s 1; switch -- $y {a - b {set r AB; set s AB} default {incr r; incr s}}; puts "$r $s"}
p a
p z""")
add("sw_regexp_matchvar", """
proc p {y} {set r 0; switch -regexp -matchvar m -- $y {^(a)(b) - ^(c) {set r $m} default {lappend r d}}; puts $r}
p ab
p c
p z""", "8.5")
add("sw_regexp_matchvar_default_reads_m", """
proc p {y} {set m old; switch -regexp -matchvar m -- $y {^a(b) {set m X} default {lappend m d}}; puts $m}
p ab
p z""", "8.5")
add("sw_regexp_indexvar", """
proc p {y} {set r 0; switch -regexp -indexvar iv -- $y {^a(b) - ^c {set r $iv} default {lappend r d}}; puts $r}
p ab
p c
p z""", "8.5")
add("sw_matchvar_and_indexvar", """
proc p {y} {set r 0; switch -regexp -matchvar m -indexvar iv -- $y {^(a)b - ^c {set r [list $m $iv]} default {incr r}}; puts $r}
p ab
p c
p z""", "8.5")
add("sw_matchvar_prior_store_read", """
proc p {y} {set m keep; switch -regexp -matchvar m -- $y {^(q) {set r 1} default {append m !}}; puts $m}
p q
p z""", "8.5")
add("sw_nocase_regexp_fall_info_exists", """
proc p {y} {set r 0; switch -regexp -nocase -- $y {^a - ^b {set r AB} default {puts [info exists r]}}; puts $r}
p A
p Z""", "8.5")
add("sw_dict_read_in_arm", minv="8.5", src="""
proc p {y} {set r {k 1}; switch -- $y {a - b {set r {}} default {dict set r k 2}}; puts $r}
p a
p z""")
add("sw_array_read_in_arm", """
proc p {y} {set r(x) 1; switch -- $y {a - b {set r(x) 2} default {incr r(x) 10}}; puts $r(x)}
p a
p z""")
add("sw_lset_arm", """
proc p {y} {set r {a b c}; switch -- $y {a - b {set r {}} default {lset r 1 Q}}; puts $r}
p a
p z""")
add("sw_lappend_chain_fall_mid", """
proc p {y} {set r {}; switch -- $y {a - b - c {lappend r 1} d - e {set r X} default {lappend r def}}; puts $r}
p a
p c
p d
p e
p f""")
add("sw_two_switches", """
proc p {y} {set r 0; switch -- $y {a - b {set r 1} default {lappend r d}}; switch -- $y {a - b {set r 2} default {append r 3}}; puts $r}
p a
p z""")
add("sw_switch_then_second_read", """
proc p {y} {set r 0; switch -- $y {a - b {set r 1} default {set q $r}}; puts [info exists q]}
p a
p z""")
add("sw_in_proc_called_twice_global", """
set g 0
proc p {y} {global g; switch -- $y {a - b {set g 1} default {incr g 5}}}
p z
puts $g
p a
puts $g""")
add("sw_in_catch", """
proc p {y} {set r 0; catch {switch -- $y {a - b {set r AB} default {error E}}}; puts $r}
p a
p z""")
add("sw_in_try_86", """
proc p {y} {set r 0; try {switch -- $y {a - b {set r AB} default {incr r 3; error E}}} on error {} {puts caught}; puts $r}
p a
p z""", "8.6")

# ---- writes that may be skipped
for op, name in [("||", "or"), ("&&", "and")]:
    first_true = "1" if op == "||" else "0"
    add(f"cond_if_{name}", f"""
proc p {{c}} {{set r 0; if {{$c {op} [set r 1]}} {{puts then}} else {{puts else}}; puts $r}}
p 1
p 0""")
    add(f"cond_if_{name}_read_in_body", f"""
proc p {{c}} {{set r 0; if {{$c {op} [set r 1]}} {{puts $r}}}}
p 1
p 0""")
    add(f"cond_if_{name}_incr", f"""
proc p {{c}} {{set r 0; if {{$c {op} [incr r]}} {{}}; puts $r}}
p 1
p 0""")
    add(f"cond_elseif_{name}", f"""
proc p {{a c}} {{set r 0; if {{$a}} {{puts A}} elseif {{$c {op} [set r 1]}} {{puts B}}; puts $r}}
p 1 1
p 0 1
p 0 0""")
    add(f"cond_while_{name}", f"""
proc p {{c}} {{set r 0; set n 0; while {{$n < 2 {op} [set r $c]}} {{incr n; if {{$n > 3}} break}}; puts "$n $r"}}
p 1
p 0""")
    add(f"cond_while_{name}_first_false", f"""
proc p {{c}} {{set r 0; while {{$c {op} [set r 7]}} {{break}}; puts $r}}
p 1
p 0""")
    add(f"cond_for_{name}", f"""
proc p {{c}} {{set r 0; for {{set i 0}} {{$i < 2 {op} [set r $c]}} {{incr i}} {{if {{$i > 3}} break}}; puts "$i $r"}}
p 1
p 0""")
    add(f"cond_for_{name}_flag_first", f"""
proc p {{c}} {{set r 0; for {{set i 0}} {{$c {op} [set r 9]}} {{incr i}} {{break}}; puts $r}}
p 1
p 0""")
    add(f"cond_if_{name}_nested_paren", f"""
proc p {{c d}} {{set r 0; if {{($c {op} $d) {op} [set r 1]}} {{}}; puts $r}}
p 1 1
p 0 0
p 1 0
p 0 1""")
    add(f"cond_if_{name}_two_writes", f"""
proc p {{c}} {{set r 0; set s 0; if {{$c {op} ([set r 1] {op} [set s 1])}} {{}}; puts "$r $s"}}
p 1
p 0""")
    add(f"cond_if_{name}_loop", f"""
proc p {{l}} {{set r none; foreach c $l {{if {{$c {op} [set r $c]}} {{}}}}; puts $r}}
p {{1 1}}
p {{0 0}}
p {{1 0}}""")
add("cond_if_ternary_true_branch", """
proc p {c} {set r 0; if {$c ? [set r 1] : 0} {}; puts $r}
p 1
p 0""")
add("cond_if_ternary_false_branch", """
proc p {c} {set r 0; if {$c ? 1 : [set r 2]} {}; puts $r}
p 1
p 0""")
add("cond_if_ternary_both", """
proc p {c} {set r 0; set s 0; if {$c ? [set r 1] : [set s 2]} {}; puts "$r $s"}
p 1
p 0""")
add("cond_if_ternary_in_body_read", """
proc p {c} {set r 0; if {$c ? 1 : [set r 2]} {puts $r} else {puts no$r}}
p 1
p 0""")
add("cond_while_ternary", """
proc p {c} {set r 0; set n 0; while {$n < 1 ? 1 : [set r 3]} {incr n; if {$n > 3} break}; puts "$n $r"}
p 0""")
add("cond_while_ternary_c", """
proc p {c} {set r 0; set n 0; while {$c ? ($n < 2) : [set r 3]} {incr n; if {$n > 3} break}; puts "$n $r"}
p 1
p 0""")
add("cond_for_ternary", """
proc p {c} {set r 0; for {set i 0} {$c ? $i < 2 : [set r 4]} {incr i} {if {$i > 3} break}; puts "$i $r"}
p 1
p 0""")
add("cond_elseif_ternary", """
proc p {a c} {set r 0; if {$a} {puts A} elseif {$c ? 1 : [set r 6]} {puts B}; puts $r}
p 0 1
p 0 0""")
add("cond_if_or_chain_3", """
proc p {a b} {set r 0; if {$a || $b || [set r 1]} {puts T}; puts $r}
p 1 0
p 0 1
p 0 0""")
add("cond_if_and_chain_3", """
proc p {a b} {set r 0; if {$a && $b && [set r 1]} {puts T}; puts $r}
p 0 1
p 1 0
p 1 1""")
add("cond_if_mixed_andor", """
proc p {a b} {set r 0; if {$a && $b || [set r 1]} {puts T}; puts $r}
p 1 1
p 0 1
p 0 0""")
add("cond_if_write_first_operand", """
proc p {c} {set r 0; if {[set r 1] || $c} {puts T}; puts $r}
p 0
p 1""")
add("cond_if_write_in_second_non_short", """
proc p {c} {set r 0; if {$c < 5 && [set r 1] > 0} {puts T}; puts $r}
p 1
p 9""")
add("cond_if_use_after_both", """
proc p {c} {set r 0; if {$c || [set r 1]} {set r 5}; puts $r}
p 1
p 0""")
add("cond_if_dead_if_overwritten", """
proc p {c} {set r 0; if {$c || [set r 1]} {}; set r 9; puts $r}
p 1
p 0""")
add("cond_if_else_both_overwrite", """
proc p {c} {set r 0; if {$c || [set r 1]} {set r 2} else {set r 3}; puts $r}
p 1
p 0""")
add("cond_if_incr_after", """
proc p {c} {set r 0; if {$c || [set r 1]} {}; incr r; puts $r}
p 1
p 0""")
add("cond_if_in_loop_acc", """
proc p {l} {set r 0; foreach c $l {if {$c || [incr r]} {}}; puts $r}
p {1 0 0 1}
p {1 1}""")
add("cond_if_tail_return", """
proc p {c} {set r 0; if {$c || [set r 1]} {}; return $r}
puts [p 1]
puts [p 0]""")
add("cond_if_global_var", """
set r 0
proc p {c} {global r; if {$c || [set r 1]} {}}
p 1
puts $r
p 0
puts $r""")
add("subj_set_then_arm_reads", """
proc p {y} {set r 0; switch -- [set r $y] {a - b {set r AB} default {lappend r d}}; puts $r}
p a
p z""")
add("subj_set_incr_arm", """
proc p {y} {set r 0; switch -- [set r $y] {a {set r A} default {incr r}}; puts $r}
p 1
p a""")
add("subj_set_unused_in_arms", """
proc p {y} {set r 0; switch -- [set r $y] {a - b {puts AB} default {puts D}}; puts $r}
p a
p z""")
add("subj_set_dead_before", """
proc p {y} {set r 0; switch -- [set r $y] {a - b {puts AB} default {puts D}}; puts done}
p a
p z""")
add("subj_ternary_write", """
proc p {c y} {set r 0; switch -- [expr {$c ? $y : [set r 1]}] {a - b {puts AB} default {puts D}}; puts $r}
p 1 a
p 0 a""")
add("subj_or_write_in_expr_subject", """
proc p {c} {set r 0; switch -- [expr {$c || [set r 1]}] {0 - 1 {puts bool} default {puts D}}; puts $r}
p 1
p 0""")
add("subj_set_in_if_cond", """
proc p {y} {set r 0; if {[switch -- [set r $y] {a - b {expr 1} default {expr 0}}]} {puts yes}; puts $r}
p a
p z""")

# ---- negatives: O109/O126/O125 must still fire
add("neg_all_arms_overwrite", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} c {set r C} default {set r D}}; puts $r}
p a
p c
p z""")
add("neg_all_arms_overwrite_glob", """
proc p {y} {set r 0; switch -glob -- $y {a* - b* {set r AB} default {set r D}}; puts $r}
p a1
p z""")
add("neg_all_arms_overwrite_nodefault_dead", """
proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {set r D}}; set r}
puts [p a]
puts [p z]""")
add("neg_all_arms_overwrite_nested", """
proc p {x y} {set r 0; switch -- $x {a {switch -- $y {1 {set r 1} default {set r 2}}} default {set r 3}}; puts $r}
p a 1
p a 2
p z 1""")
add("neg_truly_dead", """
proc p {} {set r 0; set r 1; puts $r}
p""")
add("neg_truly_dead_in_proc_end", """
proc p {} {set r 0; set s 5; return done}
puts [p]""")
add("neg_dead_before_switch", """
proc p {y} {set r 0; set r 1; switch -- $y {a - b {puts AB} default {puts D}}; puts $r}
p a
p z""")
add("neg_dead_dup_store", """
proc p {y} {set r $y; set r $y; switch -- $y {a - b {puts AB} default {puts D}}; puts $r}
p a
p z""")
add("neg_dead_in_arm", """
proc p {y} {switch -- $y {a - b {set t 1; set t 2; puts $t} default {set t 3; puts $t}}}
p a
p z""")
add("neg_dead_after_switch_read", """
proc p {y} {set r 0; switch -- $y {a - b {puts AB} default {puts D}}; set r 2; puts done}
p a""")
add("neg_sink_into_default", """
proc p {y} {set r [string length $y]; switch -- $y {a {puts A} default {puts $r}}}
p a
p zzz""")
add("neg_sink_into_default_84", """
proc p {y} {set r [string length $y]; switch $y {a {puts A} default {puts $r}}}
p a
p zzz""")
add("neg_sink_into_if", """
proc p {y c} {set r [string length $y]; if {$c} {puts $r}; puts end}
p abc 1
p abc 0""")
add("neg_cond_both_branches_overwrite", """
proc p {c} {set r 0; if {$c} {set r 1} else {set r 2}; puts $r}
p 1
p 0""")
add("neg_cond_always_executed_write", """
proc p {c} {set r 0; if {[set r 1] && $c} {puts T}; puts $r}
p 1
p 0""")
add("neg_cond_dead_store_with_or", """
proc p {c} {set r 0; if {$c || [set r 1]} {puts T}; puts done}
p 1
p 0""")
add("neg_switch_default_overwrite_arms_unused", """
proc p {y} {set r 0; switch -- $y {a - b {puts AB} default {set r D}}; puts done}
p a
p z""")
add("neg_loop_final_store", """
proc q {} {for {} {0} {} {}; set v 7}
puts [q]""")

add("neg_sink_c270_like", """
proc p {y} {set r 0; switch $y {a {puts A} default {incr r 3; puts $r}}}
p a
p b""")
add("neg_sink_default_only_glob", """
proc p {y} {set r [string length $y]; switch -glob -- $y {a* - b* {puts AB} default {puts $r}}}
p a
p zzz""")

def main():
    d = os.path.join(HERE, "fx")
    os.makedirs(d, exist_ok=True)
    for f in os.listdir(d):
        os.remove(os.path.join(d, f))
    for name, minv, src in F:
        body = ("# min %s\n" % minv if minv != "8.4" else "") + src
        open(os.path.join(d, name + ".tcl"), "w").write(body)
    print(len(F), "fixtures")
main()
