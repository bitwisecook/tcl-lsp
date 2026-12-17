#!/usr/bin/env python3
"""Generate the adversarial tcltest W210 fixtures for the #3066 validation.

Writes fx/*.test and fx/manifest.json.  Each fixture has one or more targets:
  var     variable name the W210 message names
  token   source text whose first occurrence locates the read ($ of the read, or var for `incr x`)
  off     column offset from the start of token to the variable-name/`$` anchor
  scope   "in" = a tcltest shape #3066 claims; "out" = shape the PR does not claim (user procs, eval of strings)
  ind     True = tclsh outcome depends on a runtime condition a static analyser cannot know
  mode    "read" (truth = tclsh output has can't read "var") or "nofail" (truth = no FAILED in output)
Truth always comes from the pinned tclsh in run.py, not from here; `intent` is only my expectation
and run.py reports every row where tclsh disagrees with it (a generator mistake, not a product bug).
"""
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
FX = os.path.join(HERE, "fx")

SPELL = {
    "glob": ("package require tcltest\nnamespace import ::tcltest::*\n", "test"),
    "one": ("package require tcltest\nnamespace import ::tcltest::test\n", "test"),
    "rel": ("package require tcltest\nnamespace import tcltest::test\n", "test"),
    "qual": ("package require tcltest\n", "::tcltest::test"),
    "qrel": ("package require tcltest\n", "tcltest::test"),
}

FIXTURES = []  # dicts


def add(name, spells, body, targets, header=None, **kw):
    """body uses @T@ for the test command spelling; targets: list of dicts or var-name strings."""
    for sp in spells:
        hdr, cmd = SPELL[sp]
        if header is not None:
            hdr = header
        pre = "::tcltest::" if sp in ("qual", "qrel") else ""
        src = hdr + body.replace("@T@", cmd).replace("@TC@", pre + "testConstraint").replace("@CM@", pre + "customMatch")
        if not src.endswith("\n"):
            src += "\n"
        tg = []
        for t in targets:
            if isinstance(t, str):
                t = {"var": t}
            t = dict(t)
            t.setdefault("token", "$" + t["var"])
            t.setdefault("off", 0)
            t.setdefault("intent", "E")
            t.setdefault("mode", "read")
            t.setdefault("scope", kw.get("scope", "in"))
            t.setdefault("ind", kw.get("ind", False))
            tg.append(t)
        FIXTURES.append(dict(name=f"{name}_{sp}", group=name.split("_")[0][0], spelling=sp, src=src, targets=tg,
                             note=kw.get("note", "")))


def E(var, **kw):
    return dict(var=var, intent="E", **kw)


def OK(var, **kw):
    return dict(var=var, intent="ok", **kw)


S3 = ["glob", "one", "qual"]
S5 = ["glob", "one", "rel", "qual", "qrel"]
S2 = ["glob", "qual"]

# ---------------------------------------------------------------- core phases (group c)
add("c01_body_unset", S5, "@T@ t1 {d} -body {puts $c01v}\n", [E("c01v")], note="plain early read in -body")
add("c02_setup_sets_body_reads", S5, "@T@ t1 {d} -setup {set c02v 1} -body {puts $c02v}\n", [OK("c02v")], note="setup then body")
add("c03_cleanup_sets_after_body", S5, "@T@ t1 {d} -body {puts $c03v} -cleanup {set c03v 1}\n", [E("c03v")], note="set in cleanup, read in body")
add("c04_setup_reads_unset", S3, "@T@ t1 {d} -setup {puts $c04v} -body {}\n", [E("c04v")], note="read in setup")
add("c05_cleanup_reads_unset", S3, "@T@ t1 {d} -body {} -cleanup {puts $c05v}\n", [E("c05v")], note="read in cleanup")
add("c06_body_sets_cleanup_reads", S3, "@T@ t1 {d} -body {set c06v 1} -cleanup {puts $c06v} -result 1\n", [OK("c06v")], note="body then cleanup")
add("c07_read_then_set_same_body", S5, "@T@ t1 {d} -body {puts $c07v; set c07v 1}\n", [E("c07v")], note="read before set in one body")
add("c08_options_reversed_cleanup_body_setup", S3, "@T@ t1 {d} -cleanup {puts $c08v} -body {set c08v 1} -setup {} -result 1\n", [OK("c08v")], note="phase order not option order")
add("c09_options_reversed_body_setup", S3, "@T@ t1 {d} -body {puts $c09v} -setup {set c09v 1}\n", [OK("c09v")], note="setup after body textually")
add("c10_options_reversed_cleanup_body", S3, "@T@ t1 {d} -cleanup {set c10v 1} -body {puts $c10v}\n", [E("c10v")], note="cleanup textually first, runs last")
add("c11_positional_4arg", S5, "@T@ t1 {d} {puts $c11v} {}\n", [E("c11v")], note="positional name desc script expected")
add("c12_positional_5arg_constraints", S3, "@T@ t1 {d} {} {puts $c12v} {}\n", [E("c12v")], note="positional with constraints")
add("c13_toplevel_set_before", S3, "set c13v 1\n@T@ t1 {d} -body {puts $c13v}\n", [OK("c13v")], note="global set before test")
add("c14_toplevel_set_after", S3, "@T@ t1 {d} -body {puts $c14v}\nset c14v 1\n", [E("c14v")], note="global set after test")
add("c15_t1_sets_t2_reads", S3, "@T@ t1 {d} -body {set c15v 1} -result 1\n@T@ t2 {d} -body {puts $c15v}\n", [OK("c15v")], note="vars persist across tests in the caller frame")
add("c16_t1_reads_t2_sets", S3, "@T@ t1 {d} -body {puts $c16v}\n@T@ t2 {d} -body {set c16v 1} -result 1\n", [E("c16v")], note="read in earlier test")
add("c17_cleanup_unset_then_next_reads", S3,
    "@T@ t1 {d} -setup {set c17v 1} -body {} -cleanup {unset c17v}\n@T@ t2 {d} -body {puts $c17v}\n", [E("c17v")], note="cleanup unset kills the var for the next test")
add("c18_setup_sets_next_test_reads", S3, "@T@ t1 {d} -setup {set c18v 1} -body {}\n@T@ t2 {d} -body {puts $c18v}\n", [OK("c18v")], note="no cleanup, var survives")
add("c19_third_test_reads", S3, "@T@ t1 {d} -body {}\n@T@ t2 {d} -body {}\n@T@ t3 {d} -body {puts $c19v}\n", [E("c19v")], note="third test checked (#2913)")
add("c20_body_sets_next_setup_reads", S3, "@T@ t1 {d} -body {set c20v 1} -result 1\n@T@ t2 {d} -setup {puts $c20v} -body {}\n", [OK("c20v")], note="")

# eager / quoting
add("c21_eager_in_name", S2, "@T@ t$c21v {d} -body {}\n", [E("c21v")], note="substitution in test name is eager")
add("c22_eager_in_result", S2, "@T@ t1 {d} -body {} -result $c22v\n", [E("c22v")], note="eager read in -result")
add("c23_eager_dq_body", S2, "@T@ t1 {d} -body \"puts $c23v\"\n", [E("c23v")], note="double-quoted body substitutes at call")
add("c24_escaped_dq_body", S2, "@T@ t1 {d} -body \"puts \\$c24v\"\n", [E("c24v")], note="escaped $ in dq body is a body read")
add("c26_eager_in_constraints", S2, "@T@ t1 {d} -constraints $c26v -body {}\n", [E("c26v")], note="eager read in -constraints")
add("c27_catch_in_body", S2, "@T@ t1 {d} -body {catch {puts $c27v} c27m; puts \"MSG:$c27m\"}\n", [E("c27v")], note="read fails inside catch (caught)")
add("c28_info_exists_guard", S2, "@T@ t1 {d} -body {if {[info exists c28v]} {puts $c28v}}\n", [OK("c28v")], note="guarded read")
add("c29_info_exists_then_set", S2, "@T@ t1 {d} -body {if {![info exists c29v]} {set c29v 1}; puts $c29v}\n", [OK("c29v")], note="guarded set")
add("c30_set_unset_read", S2, "@T@ t1 {d} -body {set c30v 1; unset c30v; puts $c30v}\n", [E("c30v")], note="unset then read")
add("c31_switch_no_match", S2, "@T@ t1 {d} -body {switch y {x {set c31v 1}}; puts $c31v}\n", [E("c31v")], note="switch arm not taken")
add("c32_for_read_then_set", S2, "@T@ t1 {d} -body {for {set i 0} {$i<2} {incr i} {puts $c32v; set c32v 1}}\n", [E("c32v")], note="first iteration reads unset")
add("c33_array_elem_missing", S2, "@T@ t1 {d} -setup {array set c33a {k 1}} -body {puts $c33a(z)}\n@T@ t2 {d} -body {puts $c33a(k)}\n",
    [E("c33a", token="$c33a(z)", tname="c33a(z)"), OK("c33a", token="$c33a(k)", tname="c33a(k)")], note="array element missing vs present")
add("c34_incr_unset", S2, "@T@ t1 {d} -body {incr c34v}\n", [E("c34v", token="incr c34v", off=5)], note="incr of unset var reads it")
add("c35_global_cmd", S2, "set c35v 1\n@T@ t1 {d} -body {global c35v; puts $c35v}\n", [OK("c35v")], note="global in body at top level")
add("c36_variable_cmd", S2, "@T@ t1 {d} -body {variable c36v; puts $c36v}\n", [E("c36v")], note="variable without value does not define")
add("c37_upvar_to_set_global", S2, "set c37g 1\n@T@ t1 {d} -body {upvar #0 c37g c37l; puts $c37l}\n", [OK("c37l")], note="upvar alias of set global")
add("c38_upvar_to_unset_global", S2, "@T@ t1 {d} -body {upvar #0 c38g c38l; puts $c38l}\n", [E("c38l")], note="upvar alias of unset global")
add("c39_eval_brace", S2, "@T@ t1 {d} -body {eval {puts $c39v}}\n", [E("c39v")], note="eval with braced script")
add("c40_uplevel0_brace", S2, "@T@ t1 {d} -body {uplevel 0 {puts $c40v}}\n", [E("c40v")], note="uplevel 0 braced")
add("c41_uplevel0_set_then_read", S2, "@T@ t1 {d} -body {uplevel 0 {set c41v 1}; puts $c41v}\n", [OK("c41v")], note="uplevel 0 set then read")
add("c42_eval_dynamic_string", S2, "@T@ t1 {d} -body {set c42c {puts $c42v}; eval $c42c}\n", [E("c42v", scope="out")], note="read hidden in a runtime string")
add("c43_rc_error_dead_set", S2,
    "@T@ t1 {d} -body {error boom; set c43v 1} -returnCodes error -result boom\n@T@ t2 {d} -body {puts $c43v}\n", [E("c43v")], note="set after error never runs")
add("c44_rc_error_set_before", S2,
    "@T@ t1 {d} -body {set c44v 1; error boom} -returnCodes error -result boom\n@T@ t2 {d} -body {puts $c44v}\n", [OK("c44v")], note="set before error survives")
add("c45_rc_error_read_unset", S2,
    "@T@ t1 {d} -body {puts $c45v} -returnCodes error -result {can't read \"c45v\": no such variable}\n", [E("c45v", mode="nofail")], note="expected error masks the failure; tclsh stays silent")
add("c46_constraint_true", S2, "@TC@ c46 1\n@T@ t1 {d} -constraints c46 -body {puts $c46v}\n", [E("c46v")], note="constraint satisfied")
add("c47_constraint_false", S2, "@TC@ c47 0\n@T@ t1 {d} -constraints c47 -body {puts $c47v}\n", [OK("c47v", ind=True)], note="body skipped at run time")
add("c48_constraint_dynamic", S2, "@TC@ c48 [info exists ::env(NOPE_C48_XYZ)]\n@T@ t1 {d} -constraints c48 -body {puts $c48v}\n", [OK("c48v", ind=True)], note="constraint depends on environment")
add("c49_custommatch_read", S2,
    "proc c49match {e a} {return 1}\n@CM@ c49m c49match\n@T@ t1 {d} -match c49m -result x -body {puts $c49v}\n", [E("c49v")], note="customMatch test with early read")
add("c50_custommatch_set", S2,
    "proc c50match {e a} {return 1}\n@CM@ c50m c50match\n@T@ t1 {d} -match c50m -result x -body {set c50v 1; list $c50v}\n", [OK("c50v")], note="customMatch, set then read")

# ---------------------------------------------------------------- structural wrappers (group s)
add("s01_in_if_true", S2, "if {1} {\n    @T@ t1 {d} -body {puts $s01v}\n}\n", [E("s01v")], note="")
add("s02_in_if_false", S2, "if {0} {\n    @T@ t1 {d} -body {puts $s02v}\n}\n", [OK("s02v")], note="dead branch, never executes")
add("s03_in_if_var_cond", S2, "set s03c 1\nif {$s03c} {\n    @T@ t1 {d} -body {puts $s03v}\n}\n", [E("s03v")], note="")
add("s04_if_else_both_set", S2, "set s04c 1\nif {$s04c} {set s04v 1} else {set s04v 2}\n@T@ t1 {d} -body {puts $s04v}\n", [OK("s04v")], note="")
add("s05_if_one_branch_set", S2, "set s05c 0\nif {$s05c} {set s05v 1}\n@T@ t1 {d} -body {puts $s05v}\n", [E("s05v")], note="runtime-false condition, set skipped")
add("s06_foreach_read_unset", S2, "foreach s06i {1 2} {\n    @T@ t$s06i {d} -body {puts $s06v}\n}\n", [E("s06v")], note="test per iteration")
add("s07_foreach_loopvar_read", S2, "foreach s07i {1 2} {\n    @T@ t$s07i {d} -body {puts $s07i}\n}\n", [OK("s07i")], note="loop variable visible in body")
add("s08_foreach_set_on_first_read_on_second", S2,
    "foreach s08i {1 2} {\n    @T@ t$s08i {d} -body {if {$s08i == 1} {set s08v 1} else {puts $s08v}}\n}\n", [OK("s08v", ind=True)], note="set on iteration 1, read on iteration 2")
add("s09_in_proc", S2, "proc s09p {} {\n    @T@ t1 {d} -body {puts $s09v}\n}\ns09p\n", [E("s09v")], note="")
add("s10_in_proc_local_set", S2, "proc s10p {} {\n    set s10v 1\n    @T@ t1 {d} -body {puts $s10v}\n}\ns10p\n", [OK("s10v")], note="body runs in proc frame")
add("s11_in_proc_global_set_not_visible", S2, "set s11v 1\nproc s11p {} {\n    @T@ t1 {d} -body {puts $s11v}\n}\ns11p\n", [E("s11v")], note="global not visible in proc frame")
add("s12_in_proc_global_decl", S2, "set s12v 1\nproc s12p {} {\n    global s12v\n    @T@ t1 {d} -body {puts $s12v}\n}\ns12p\n", [OK("s12v")], note="")
add("s13_in_namespace_eval", S2, "namespace eval s13ns {\n    @T@ t1 {d} -body {puts $s13v}\n}\n", [E("s13v")], note="")
add("s14_namespace_eval_variable", S2, "namespace eval s14ns {\n    variable s14v 1\n    @T@ t1 {d} -body {puts $s14v}\n}\n", [OK("s14v")], note="namespace variable visible")
add("s15_proc_in_namespace", S2, "namespace eval s15ns {\n    proc run {} {\n        @T@ t1 {d} -body {puts $s15v}\n    }\n}\ns15ns::run\n", [E("s15v")], note="")
add("s16_in_while", S2, "set s16n 0\nwhile {$s16n < 1} {\n    incr s16n\n    @T@ t1 {d} -body {puts $s16v}\n}\n", [E("s16v")], note="")
add("s17_in_catch", S2, "catch {\n    @T@ t1 {d} -body {puts $s17v}\n}\n", [E("s17v")], note="test inside catch script")
add("s18_in_eval_brace", S2, "eval {\n    @T@ t1 {d} -body {puts $s18v}\n}\n", [E("s18v")], note="")
add("s19_in_uplevel0", S2, "uplevel #0 {\n    @T@ t1 {d} -body {puts $s19v}\n}\n", [E("s19v")], note="")
add("s20_loopvar_after_loop", S2, "foreach s20i {1 2} {}\n@T@ t1 {d} -body {puts $s20i}\n", [OK("s20i")], note="loop var remains set after loop")
add("s21_foreach_set_unrelated_read", S2, "foreach s21i {1 2} {set s21j $s21i}\n@T@ t1 {d} -setup {} -body {puts $s21j}\n", [OK("s21j")], note="")
add("s22_regexp_setter", S2, "@T@ t1 {d} -setup {regexp {a} a s22m} -body {puts $s22m}\n", [OK("s22m")], note="regexp match var set in setup")
add("s23_scan_setter", S2, "@T@ t1 {d} -setup {scan 5 %d s23n} -body {puts $s23n}\n", [OK("s23n")], note="scan sets var")
add("s24_catch_setter", S2, "@T@ t1 {d} -setup {catch {expr 1} s24r} -body {puts $s24r}\n", [OK("s24r")], note="catch result var")
add("s25_set_in_nested_if_setup", S2, "@T@ t1 {d} -setup {if {1} {set s25v 1}} -body {puts $s25v}\n", [OK("s25v")], note="")

# ---------------------------------------------------------------- aliasing / renaming (group a)
add("a01_rename_test", ["glob"], "rename test a01t\na01t t1 {d} -body {puts $a01v}\n", [E("a01v")], note="renamed import")
add("a02_interp_alias_qualified", ["qual"], "interp alias {} a02t {} ::tcltest::test\na02t t1 {d} -body {puts $a02v}\n", [E("a02v")], note="alias to ::tcltest::test")
add("a03_interp_alias_named_test", ["qual"], "interp alias {} test {} ::tcltest::test\ntest t1 {d} -body {puts $a03v}\n", [E("a03v")], note="alias named test")
add("a04_wrapper_proc_uplevel", ["qual"],
    "proc a04t {args} {uplevel 1 [linsert $args 0 ::tcltest::test]}\na04t t1 {d} -body {puts $a04v}\n", [E("a04v", scope="out")], note="wrapper proc forwards to tcltest via uplevel")
add("a06_dynamic_command_name", ["qual"], "set a06c ::tcltest::test\n$a06c t1 {d} -body {puts $a06v}\n", [E("a06v", scope="out")], note="command name in a variable")
add("a07_import_in_namespace", ["qual"],
    "namespace eval a07ns {\n    namespace import ::tcltest::test\n    test t1 {d} -body {puts $a07v}\n}\n", [E("a07v")], note="import inside a namespace eval")
add("a08_import_ns_call_qualified", ["qual"],
    "namespace eval a08ns {namespace import ::tcltest::*}\na08ns::test t1 {d} -body {puts $a08v}\n", [E("a08v")], note="call through namespace that imported")
add("a09_import_pattern", ["qual"], "namespace import ::tcltest::t*\ntest t1 {d} -body {puts $a09v}\n", [E("a09v")], note="glob pattern t* imports test")
add("a10_import_other_name_only", ["qual"], "namespace import ::tcltest::testC*\ntest t1 {d} -body {puts $a10v}\n", [OK("a10v")], note="test not imported: invalid command, never reaches body")
add("a11_import_then_forget", ["qual"], "namespace import ::tcltest::*\nnamespace forget test\ntest t1 {d} -body {puts $a11v}\n", [OK("a11v")], note="test forgotten: invalid command")
add("a12_unimported_unqualified", ["qual"], "test t1 {d} -body {puts $a12v}\n", [OK("a12v")], header="package require tcltest\n", note="unqualified test with no import")
add("a13_no_package_qualified", ["qual"], "::tcltest::test t1 {d} -body {puts $a13v}\n", [OK("a13v")], header="", note="::tcltest::test without package require")
add("a14_import_after_use", ["qual"], "catch {test t1 {d} -body {puts $a14v}}\nnamespace import ::tcltest::test\ntest t2 {d} -body {puts $a14w}\n",
    [OK("a14v"), E("a14w")], note="first call precedes import (invalid command, caught)")
add("a15_import_force_rename_back", ["qual"], "namespace import ::tcltest::test\nrename test a15old\nproc test {args} {puts hi}\ntest t1 {d} -body {puts $a15v}\na15old t2 {d} -body {puts $a15w}\n",
    [OK("a15v"), E("a15w")], note="renamed import and a user proc test")

# ---------------------------------------------------------------- user-defined test (group u)
add("u01_user_proc_no_tcltest", ["qual"], "proc test {args} {puts hi}\ntest t1 {d} -body {puts $u01v}\n", [OK("u01v")], header="", note="user proc test, no tcltest")
add("u02_user_proc_overrides_import", ["glob", "one"], "proc test {args} {puts hi}\ntest t1 {d} -body {puts $u02v}\n", [OK("u02v")], note="user proc replaces the imported test")
add("u03_user_proc_evals_body", ["qual"], "proc test {name desc args} {uplevel 1 [lindex $args 1]}\ntest t1 {d} -body {puts $u03v}\n", [E("u03v", scope="out")], header="",
    note="user test proc that evaluates the body (not tcltest)")
add("u04_user_proc_in_namespace_shadows", ["glob"], "namespace eval u04ns {\n    proc test {args} {puts hi}\n    test t1 {d} -body {puts $u04v}\n}\n", [OK("u04v")], note="namespace-local proc shadows the global import")
add("u05_qualified_with_user_proc", ["glob"], "proc test {args} {puts hi}\n::tcltest::test t1 {d} -body {puts $u05v}\ntest t2 {d} -body {puts $u05w}\n", [E("u05v"), OK("u05w")],
    note="qualified call is tcltest, unqualified is the user proc")
add("u06_user_proc_defined_later", ["glob"], "test t1 {d} -body {puts $u06v}\nproc test {args} {puts hi}\ntest t2 {d} -body {puts $u06w}\n", [E("u06v"), OK("u06w")], note="user proc defined after the first call")
add("u07_other_namespace_test_proc", ["glob"], "namespace eval u07ns {proc test {args} {puts hi}}\ntest t1 {d} -body {puts $u07v}\n", [E("u07v")], note="proc test in another namespace does not shadow")
add("u08_user_proc_in_proc_ns", ["qual"],
    "namespace eval u08ns {\n    proc test {args} {puts hi}\n    proc run {} {\n        test t1 {d} -body {puts $u08v}\n    }\n}\nu08ns::run\n", [OK("u08v")], header="package require tcltest\n", note="ns proc test used inside ns proc, tcltest not imported")
add("u09_proc_named_testx", ["glob"], "proc testx {args} {puts hi}\ntestx t1 {d} -body {puts $u09v}\n", [OK("u09v")], note="similarly named user proc")
add("u10_user_test_with_import_after", ["qual"], "proc test {args} {puts hi}\nnamespace import -force ::tcltest::test\ntest t1 {d} -body {puts $u10v}\n", [E("u10v")], note="import -force replaces the user proc")

# ---------------------------------------------------------------- misc (group m)
add("m01_mixed_spellings", ["glob"],
    "namespace import ::tcltest::test\ntest t1 {d} -body {puts $m01a}\n::tcltest::test t2 {d} -body {puts $m01b}\ntcltest::test t3 {d} -body {puts $m01c}\n",
    [E("m01a"), E("m01b"), E("m01c")], note="three spellings in one file")
add("m02_twelve_tests_last_reads", ["glob", "qual"],
    "".join("@T@ t%d {d} -body {set m02v%d 1} -result 1\n" % (i, i) for i in range(1, 12)) + "@T@ t12 {d} -body {puts $m02w}\n", [E("m02w")], note="12th test still checked")
add("m03_comment_with_dollar", ["glob", "qual"], "@T@ t1 {d} -body {\n    # puts $m03v\n    return ok\n} -result ok\n", [OK("m03v")], note="$ inside a Tcl comment is not a read")
add("m04_braced_and_escaped_dollar", ["glob", "qual"], "@T@ t1 {d} -body {puts {$m04a}; puts \\$m04b}\n", [OK("m04a"), OK("m04b")], note="braced and backslash-escaped dollars")
add("m07_proc_defined_in_setup", ["glob", "qual"], "@T@ t1 {d} -setup {proc m07h {} {return $m07x}} -body {m07h}\n", [E("m07x")], note="proc body read, run from the test body")
add("m08_cleanup_unset_then_setup", ["glob", "qual"],
    "@T@ t1 {d} -setup {set m08v 1} -body {} -cleanup {unset m08v}\n@T@ t2 {d} -setup {set m08v 2} -body {puts $m08v}\n", [OK("m08v")], note="unset in cleanup, set again in next setup")
add("m09_dollar_in_description", ["glob", "qual"], "@T@ t1 {desc with $m09v} -body {}\n", [OK("m09v")], note="braced description")
add("m10_body_from_variable", ["glob", "qual"], "set m10b {puts $m10v}\n@T@ t1 {d} -body $m10b\n", [E("m10v", scope="out")], note="computed body string (-body $body)")
add("m10b_body_positional_variable", ["glob", "qual"], "set m10c {puts $m10w}\n@T@ t1 {d} $m10c {}\n", [E("m10w", scope="out")], note="computed body string (positional)")
add("m10c_body_from_list", ["glob", "qual"], "@T@ t1 {d} -body [concat puts {$m10x}]\n", [E("m10x", scope="out")], note="body built with [concat puts {$m10x}]")
add("m15_braced_varname", ["glob", "qual"], "@T@ t1 {d} -body {puts ${m15v}}\n", [E("m15v", token="${m15v}")], note="${name} form")
add("m16_qualified_global", ["glob", "qual"], "@T@ t1 {d} -body {puts $::m16v}\n", [E("::m16v", token="$::m16v")], note="$::name read")
add("m18_one_arg_set", ["glob", "qual"], "@T@ t1 {d} -body {puts [set m18v]}\n", [E("m18v", token="set m18v", off=4)], note="[set x] reads x")
add("m19_line_continuation", ["glob", "qual"], "@T@ t1 {d} -body {puts \\\n        $m19v}\n", [E("m19v")], note="backslash-newline inside the body")
add("m20_if_unbraced_cond", ["glob", "qual"], "@T@ t1 {d} -body {if $m20v {puts x}}\n", [E("m20v")], note="")
add("m21_utf8_before_read", ["glob", "qual"], "@T@ t1 {d} -body {puts \"\u00e9\u00e9\u00e9 $m21v\"}\n", [E("m21v")], note="non-ASCII before the read (column units)")
add("m22_crlf", ["glob"], "@T@ t1 {d} -body {\r\n    puts $m22v\r\n}\r\n", [E("m22v")], note="CRLF line endings")
add("m23_continuation_between_options", ["glob", "qual"], "@T@ t1 {d} \\\n    -body {puts $m23v}\n", [E("m23v")], note="line continuation before -body")
add("m24_tab_indent", ["glob", "qual"], "@T@ t1 {d} -body {\n\t\tputs $m24v\n}\n", [E("m24v")], note="tab indentation")
add("m25_setup_multiline_set", ["glob", "qual"], "@T@ t1 {d} -setup {\n    set m25a 1\n    set m25b 2\n} -body {\n    puts $m25a\n    puts $m25c\n}\n", [OK("m25a"), E("m25c")], note="two reads, one defined in setup")
add("m26_body_dict_free_array", ["glob", "qual"], "@T@ t1 {d} -setup {array set m26a {x 1}} -body {puts [array size m26a]; puts $m26b}\n", [E("m26b")], note="array in setup, unrelated scalar read")
add("m27_test_then_cleanuptests", ["glob"], "@T@ t1 {d} -body {puts $m27v}\ncleanupTests\n", [E("m27v")], note="cleanupTests after the test (exits the script)", header="package require tcltest\nnamespace import ::tcltest::*\n")

# ---------------------------------------------------------------- eager substitutions of SET variables (group e)
add("e01_eager_name_after_set", S5, "set e01n 5\n@T@ t$e01n {d} -body {}\n", [OK("e01n")], note="eager read of an already-set global in the test name")
add("e02_eager_desc_after_set", S2, "set e02d desc\n@T@ t1 $e02d -body {}\n", [OK("e02d")], note="eager read in the description")
add("e03_eager_result_after_set", S2, "set e03r 1\n@T@ t1 {d} -body {set x 1} -result $e03r\n", [OK("e03r")], note="eager read in -result")
add("e04_foreach_loopvar_in_name", S5, "foreach e04i {1 2} {\n    @T@ t$e04i {d} -body {}\n}\n", [OK("e04i")], note="loop variable in the test name")
add("e05_foreach_pairs_eager", S2, "foreach {e05n e05v} {a 1 b 2} {\n    @T@ t-$e05n {d} -body {} -result $e05v\n}\n", [OK("e05n", token="$e05n"), OK("e05v", token="$e05v")], note="foreach pairs in name and result")
add("e06_proc_local_eager", S2, "proc e06p {} {\n    set e06n 5\n    @T@ t1 {d} -body {} -result $e06n\n}\ne06p\n", [OK("e06n")], note="proc local set then eager read")
add("e07_for_loop_eager", S2, "for {set e07i 0} {$e07i < 2} {incr e07i} {\n    @T@ t$e07i {d} -body {}\n}\n", [OK("e07i")], note="for-loop counter in the name")
add("e08_proc_arg_eager", S2, "proc e08p {n} {\n    @T@ t$n {d} -body {}\n}\ne08p 1\n", [OK("n")], note="proc argument in the name")
add("e09_eager_list_value", S2, "foreach e09i {1 2} {\n    @T@ t1 [list x $e09i] -body {}\n}\n", [OK("e09i")], note="loop var in a [list] argument")
add("e10_eager_in_constraints_after_set", S2, "set e10c {}\n@T@ t1 {d} -constraints $e10c -body {}\n", [OK("e10c")], note="eager read of a set constraints variable")
add("e11_eager_dq_body_after_set", S2, "set e11v 1\n@T@ t1 {d} -body \"set e11w $e11v\"\n", [OK("e11v")], note="double-quoted body substitutes a set variable")
add("e12_eager_after_set_in_earlier_test", S2, "@T@ t1 {d} -body {set e12v 1} -result 1\n@T@ t2 {d} -result $e12v -body {}\n", [OK("e12v")], note="eager read of a var set by an earlier test body")

# ---------------------------------------------------------------- setters inside selected scripts (group b)
SETTERS = [
    ("regexp", "regexp {a} a b01v", "b01v"),
    ("regsub", "regsub a a b b02v", "b02v"),
    ("scan", "scan 5 %d b03v", "b03v"),
    ("binscan", "binary scan A a b04v", "b04v"),
    ("lappend", "lappend b05v 1", "b05v"),
    ("append", "append b06v x", "b06v"),
    ("incr", "set b07v 0; incr b07v", "b07v"),
    ("catch", "catch {expr 1} b08v", "b08v"),
    ("foreach", "foreach b09v {1} {}", "b09v"),
    ("arrayset", "array set b10v {k 1}", "b10v(k)"),
    ("upvar0", "set b11g 1; upvar 0 b11g b11v", "b11v"),
    ("lassign", "lassign {1 2} b13v b13w", "b13v"),
    ("dictset", "dict set b14v k 1", "b14v"),
    ("dictfor", "dict for {b15k b15v} {a 1} {}", "b15v"),
    ("dictwith", "set b16d {a 1}; dict with b16d {}", "a"),
    ("tryon", "try {error x} on error {b17v} {}", "b17v"),
    ("switchmatch", "switch -regexp -matchvar b18m -- a {a {}}", "b18m"),
    ("gets", "gets [open /dev/null r] b19v", "b19v"),
    ("lmap", "lmap b20v {1} {}", "b20v"),
    ("set", "set b21v 1", "b21v"),
    ("unsetset", "set b22v 1; unset b22v; set b22v 2", "b22v"),
]
for nm, setter, var in SETTERS:
    tok = "$" + var
    base = var.split("(")[0]
    add(f"b_{nm}_same_body", S2, "@T@ t1 {d} -body {" + setter + "; puts $" + var + "}\n", [OK(base, token=tok, tname=var)], note=f"{setter} then read in the same body")
    add(f"b_{nm}_setup_to_body", ["glob"], "@T@ t1 {d} -setup {" + setter + "} -body {puts $" + var + "}\n", [OK(base, token=tok, tname=var)], note=f"{setter} in setup, read in body")
add("b_regexp_toplevel_to_body", ["glob"], "regexp {a} a b23v\n@T@ t1 {d} -body {puts $b23v}\n", [OK("b23v")], note="top-level setter then body read (works)")
add("b_regexp_body_to_cleanup", ["glob"], "@T@ t1 {d} -body {regexp {a} a b24v} -cleanup {puts $b24v} -result 1\n", [OK("b24v")], note="setter in body, read in cleanup")

# ---------------------------------------------------------------- later set / catch anchoring (group x)
add("x01_set_after_test_early_read", S5, "@T@ t1 {d} -body {puts $x01v}\nset x01v 1\n", [E("x01v")], note="a later top-level set must not hide the earlier read")
add("x02_set_after_in_proc", S2, "@T@ t1 {d} -body {puts $x02v}\nproc x02p {} {set x02v 1}\n", [E("x02v")], note="set in a proc is a different scope")
add("x03_set_after_unrelated_between", S2, "@T@ t1 {d} -body {puts $x03v}\nputs hello\nset x03v 1\nputs $x03v\n", [E("x03v")], note="later set and read of the same variable")
add("x04_two_tests_then_set", S2, "@T@ t1 {d} -body {puts $x04v}\n@T@ t2 {d} -body {puts $x04v}\nset x04v 1\n", [E("x04v")], note="both tests read before the set")
add("x05_in_catch_anchor", S5, "catch {\n    @T@ t1 {d} -body {puts $x05v}\n}\n", [E("x05v")], note="test in catch script: anchor must be the read, on line 2")
add("x06_in_catch_with_set_after", S2, "catch {\n    @T@ t1 {d} -body {puts $x06v}\n}\nset x06v 1\n", [E("x06v")], note="in catch plus later set")
add("x07_in_if_with_set_after", S2, "if {1} {\n    @T@ t1 {d} -body {puts $x07v}\n}\nset x07v 1\n", [E("x07v")], note="in if plus later set")
add("x08_in_proc_with_later_set_global", S2, "proc x08p {} {\n    @T@ t1 {d} -body {puts $x08v}\n}\nx08p\nset x08v 1\n", [E("x08v")], note="proc local read, global set later")


def main():
    os.makedirs(FX, exist_ok=True)
    for f in os.listdir(FX):
        if f.endswith(".test") or f == "manifest.json":
            os.remove(os.path.join(FX, f))
    names = set()
    manifest = []
    for fx in FIXTURES:
        assert fx["name"] not in names, fx["name"]
        names.add(fx["name"])
        with open(os.path.join(FX, fx["name"] + ".test"), "w", encoding="utf-8", newline="") as fh:
            fh.write(fx["src"])
        src = fx["src"]
        for t in fx["targets"]:
            i = src.index(t["token"])
            line = src.count("\n", 0, i) + 1
            ls = src.rfind("\n", 0, i) + 1
            col_chars = len(src[ls:i]) + t["off"] + 1
            col_bytes = len(src[ls:i].encode()) + t["off"] + 1
            t.update(line=line, col=col_chars, col_bytes=col_bytes)
        manifest.append({k: fx[k] for k in ("name", "group", "spelling", "targets", "note")})
    with open(os.path.join(FX, "manifest.json"), "w") as fh:
        json.dump(manifest, fh, indent=1)
    print(len(manifest), "fixtures,", sum(len(m["targets"]) for m in manifest), "targets")


if __name__ == "__main__":
    main()
