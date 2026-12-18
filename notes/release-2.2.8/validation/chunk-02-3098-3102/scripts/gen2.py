#!/usr/bin/env python3
"""gen2.py OUTDIR : second fixture batch added after the multi-test eager-word finding (>=2 tests per block)."""
import json, sys, os
sys.argv = [sys.argv[0], sys.argv[1]]
out = sys.argv[1]; os.makedirs(out, exist_ok=True)
HDR = {"imp": ("package require tcltest\nnamespace import ::tcltest::*\n", "test"),
       "qual": ("package require tcltest\n", "::tcltest::test"),
       "one": ("package require tcltest\nnamespace import ::tcltest::test\n", "test")}
T = {
 "m_name_after_test":      "set n 1\nTEST t1 {d} -body {}\nTEST u$n {d} -body {}",
 "m_name_both":            "set n 1\nTEST t$n {d} -body {}\nTEST u$n {d} -body {}",
 "m_desc_after_test":      "set n 1\nTEST t1 {d} -body {}\nTEST u1 \"d $n\" -body {}",
 "m_result_after_test":    "set n 1\nTEST t1 {d} -body {}\nTEST u1 {d} -body {expr 1} -result $n",
 "m_constraints_after_test":"set n 1\nTEST t1 {d} -body {}\nTEST u1 {d} -constraints $n -body {}",
 "m_three_tests":          "set n 1\nTEST a$n {d} -body {}\nTEST b$n {d} -body {}\nTEST c$n {d} -body {}",
 "m_foreach_two":          "foreach i {1 2} {\n    TEST a-$i {d} -body {}\n    TEST b-$i {d} -body {}\n}",
 "m_foreach_three":        "foreach i {1 2} {\n    TEST a-$i {d} -body {}\n    TEST b-$i {d} -body {}\n    TEST c-$i {d} -body {}\n}",
 "m_for_two":              "for {set i 0} {$i < 2} {incr i} {\n    TEST a$i {d} -body {}\n    TEST b$i {d} -body {}\n}",
 "m_proc_arg_two":         "proc run {n} {\n    TEST a$n {d} -body {}\n    TEST b$n {d} -body {}\n}\nrun 1",
 "m_proc_local_two":       "proc run {} {\n    set n 1\n    TEST a$n {d} -body {}\n    TEST b$n {d} -body {}\n}\nrun",
 "m_puts_between":         "set n 1\nTEST t1 {d} -body {}\nputs hi\nTEST u$n {d} -body {}",
 "m_set_between":          "set n 1\nTEST t1 {d} -body {}\nset n 2\nTEST u$n {d} -body {}",
 "m_set_other_between":    "set n 1\nTEST t1 {d} -body {}\nset m 2\nTEST u$n {d} -body {}",
 "m_qualified_var":        "set ::n 1\nTEST t1 {d} -body {}\nTEST u$::n {d} -body {}",
 "m_array_elem":           "set a(1) 1\nTEST t1 {d} -body {}\nTEST u$a(1) {d} -body {}",
 "m_dq_body_after_test":   "set x 1\nTEST t1 {d} -body {}\nTEST u1 {d} -body \"puts $x\"",
 "m_unset_second":         "TEST t1 {d} -body {}\nTEST u$nope {d} -body {}",
 "m_unset_first":          "TEST t$nope {d} -body {}\nTEST u1 {d} -body {}",
 "m_unset_both":           "TEST t$nope {d} -body {}\nTEST u$nope {d} -body {}",
 "m_body_reads_set_var":   "set n 1\nTEST t1 {d} -body {}\nTEST u1 {d} -body {puts $n}",
 "m_setup_reads_set_var":  "set n 1\nTEST t1 {d} -body {}\nTEST u1 {d} -setup {puts $n} -body {}",
 "m_cleanup_reads_set_var":"set n 1\nTEST t1 {d} -body {}\nTEST u1 {d} -body {} -cleanup {puts $n}",
 "m_body_set_then_name":   "TEST t1 {d} -body {set n 1}\nTEST u$n {d} -body {}",
 "m_setup_set_then_name":  "TEST t1 {d} -setup {set n 1} -body {}\nTEST u$n {d} -body {}",
 "m_nested_foreach":       "foreach i {1} {\n    foreach j {a} {\n        TEST a$i$j {d} -body {}\n        TEST b$i$j {d} -body {}\n    }\n}",
 "m_if_two":               "set n 1\nif {1} {\n    TEST a {d} -body {}\n    TEST b$n {d} -body {}\n}",
 "m_catch_two":            "set n 1\ncatch {\n    TEST a {d} -body {}\n    TEST b$n {d} -body {}\n}",
 "m_namespace_two":        "namespace eval ns {\n    variable n 1\n    TEST a {d} -body {}\n    TEST b$n {d} -body {}\n}",
 "m_lappend_between":      "set l {}\nTEST a {d} -body {lappend l 1}\nTEST b[llength $l] {d} -body {}",
 "m_read_var_set_by_first_body": "TEST a {d} -body {set n 1}\nTEST b {d} -body {puts $n}\nTEST c {d} -body {puts $n}",
}
fx = {}
for h, (hdr, TEST) in HDR.items():
    for n, body in T.items():
        fx[f"tt2_{n}__{h}"] = hdr + body.replace("TEST", TEST) + "\n"
json.dump({k: "tcltest2" for k in fx}, open(os.path.join(out, "manifest.json"), "w"))
for k, s in fx.items(): open(os.path.join(out, k + ".tcl"), "w").write(s)
print(len(fx))
