#!/usr/bin/env python3
"""Generate adversarial fixtures for #3112 (C279) and #3113 (C281-C284).
usage: gen.py OUTDIR   -> OUTDIR/<name>.tcl and OUTDIR/manifest.json
"""
import json, sys, os
out = sys.argv[1]
os.makedirs(out, exist_ok=True)
fx = {}   # name -> (group, source)

def add(name, group, src):
    assert name not in fx, name
    fx[name] = (group, src.rstrip("\n") + "\n")

# ---------------------------------------------------------------- #3098 ----
SET = {  # setter definitions; read is always `puts $absent`
 "cmduplevel":  "set ::c uplevel\nproc Make {args} {$::c #0 {set absent 1}}",
 "cmdset":      "proc Make {} {set c set; $c ::absent 1}",
 "cmdsetloc":   "proc Make {} {set c set; $c absent 1}",
 "evallit":     "proc Make {} {eval {set ::absent 1}}",
 "evalstr":     'proc Make {} {eval "set ::absent 1"}',
 "evallist":    "proc Make {} {eval [list set ::absent 1]}",
 "evalcomp":    "proc Make {} {set v absent; eval set ::$v 1}",
 "uplvlit":     "proc Make {} {uplevel 1 {set absent 1}}",
 "uplvl0":      "proc Make {} {uplevel #0 {set absent 1}}",
 "uplvllist":   "proc Make {} {uplevel 1 [list set absent 1]}",
 "upvar1":      "proc Make {} {upvar 1 absent a; set a 1}",
 "upvar0":      "proc Make {} {upvar #0 absent a; set a 1}",
 "upvarname":   "proc Make {n} {upvar 1 $n a; set a 1}",
 "expand":      "proc Make {} {set cmd {set ::absent 1}; {*}$cmd}",
 "alias":       "proc Impl {} {set ::absent 1}\ninterp alias {} Make {} Impl",
 "aliasset":    "interp alias {} Make {} set ::absent 1",
 "nseval":      "proc Make {} {namespace eval :: {set absent 1}}",
 "apply":       "proc Make {} {apply {{} {set ::absent 1}}}",
 "applyup":     "proc Make {} {apply {{} {uplevel 2 {set absent 1}}}}",
 "trace":       "proc Lazy {a b c} {set ::absent 1}\nproc Make {} {trace add variable ::absent read Lazy}",
 "global":      "proc Make {} {global absent; set absent 1}",
 "localonly":   "proc Make {} {set absent 1}",
 "noop":        "proc Make {} {}",
 "uplvlcomp":   "set ::c uplevel\nproc Make {} {$::c 1 {set absent 1}}",
 "renameproc":  "rename proc ::saved\ninterp alias {} [string trim { proc }] {} ::saved\nproc Make {args} {uplevel 1 {set absent 1}}",
}
CALLNAME = {"upvarname": "Make absent"}
def mk(setter, arrangement, hdr):
    S = SET[setter]
    call = CALLNAME.get(setter, "Make")
    R = "puts $absent"
    arr = {
     "top":        f"{S}\n{call}\n{R}",
     "iftrue":     f"{S}\nif {{1}} {{{call}}}\n{R}",
     "ifnever":    f"{S}\nif {{[llength $::argv] > 5}} {{{call}}}\n{R}",
     "catch":      f"{S}\ncatch {{{call}}}\n{R}",
     "foreach":    f"{S}\nforeach i {{1 2}} {{{call}}}\n{R}",
     "while0":     f"{S}\nwhile {{0}} {{{call}}}\n{R}",
     "never":      f"{S}\n{R}",
     "readfirst":  f"{S}\n{R}\n{call}",
     "inproc":     f"{S}\nproc run {{}} {{{call}; puts $absent}}\nrun",
     "procthentop":f"{S}\nproc run {{}} {{{call}}}\nrun\n{R}",
     "defafter":   f"catch {{{call}}}\n{S}\n{R}",
     "redefnoop":  f"{S}\nproc Make {{args}} {{}}\n{call}\n{R}",
     "redefsetter":f"proc Make {{args}} {{}}\n{call}\n{S}\n{call}\n{R}" if setter not in ("alias","aliasset","renameproc","trace") else None,
     "renamed":    f"{S}\nrename Make Make2\nMake2\n{R}" if setter not in ("upvarname",) else f"{S}\nrename Make Make2\nMake2 absent\n{R}",
     "deleted":    f"{S}\nrename Make {{}}\ncatch {{{call}}}\n{R}",
     "nscall":     f"{S}\nnamespace eval ns {{proc go {{}} {{::{call}}}}}\nns::go\n{R}",
     "twice":      f"{S}\n{call}\n{call}\n{R}",
     "ifelse":     f"{S}\nif {{[llength $::argv] > 5}} {{set absent 0}} else {{{call}}}\n{R}",
     "switch":     f"{S}\nswitch x {{x {{{call}}} default {{}}}}\n{R}",
     "readinproc": f"{S}\n{call}\nproc show {{}} {{puts $::absent}}\nshow",
     "readlist":   f"{S}\n{call}\nputs [list $absent $absent]",
     "readarrelem":f"{S}\n{call}\nputs $absent(1)",
    }[arrangement]
    if arr is None: return None
    h = {"none": "", "pkg": "package require tcltest\n",
         "glob": "package require tcltest\nnamespace import ::tcltest::*\n",
         "msgcat": "package require msgcat\nnamespace import ::msgcat::*\n",
         "nopkg": "catch {package require nosuchpkg3112}\n"}[hdr]
    return h + arr

ARR_ALL = ["top","iftrue","ifnever","catch","foreach","while0","never","readfirst","inproc","procthentop",
           "defafter","redefnoop","redefsetter","renamed","deleted","nscall","twice","ifelse","switch","readinproc","readlist"]
for s in SET:
    for a in ARR_ALL:
        for h in ("none", "pkg", "glob"):
            # keep the matrix tractable: full arrangements for pkg/glob only on a core subset
            if h != "none" and a not in ("top","iftrue","ifnever","catch","foreach","never","readfirst","inproc","procthentop","redefnoop","renamed","nscall","twice","readinproc"):
                continue
            src = mk(s, a, h)
            if src: add(f"s3098_{s}__{a}__{h}", "3098", src)
for s in ("evallit","cmdset","uplvlit","upvar1","alias"):
    for h in ("msgcat","nopkg"):
        for a in ("top","never","readfirst","inproc"):
            add(f"s3098_{s}__{a}__{h}", "3098", mk(s, a, h))
# the exact issue shapes
add("s3098_issue_shape1", "3098", "package require tcltest\nset ::c uplevel\nproc Make {args} {$::c #0 {set absent 1}}\nMake new\nputs $absent")
add("s3098_issue_shape2", "3098", "package require tcltest\nrename proc ::saved\ninterp alias {} [string trim { proc }] {} ::saved\nproc Make {args} {uplevel 1 {set absent 1}}\nproc run {} {Make new; puts $absent}\nrun")
# extra interactions: a setter that sets a *different* variable than the one read
add("s3098_other_var_top", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set other 1}}\nMake\nputs $absent")
add("s3098_other_var_proc", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set other 1}}\nproc run {} {Make; puts $absent}\nrun")
add("s3098_two_procs_unrelated", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set absent 1}}\nproc Other {} {}\nOther\nputs $absent")
add("s3098_setter_frame_mismatch", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set absent 1}}\nproc run {} {Make}\nproc go {} {run; puts $absent}\ngo")
add("s3098_setter_frame_two_up", "3098", "package require tcltest\nproc Make {} {uplevel 2 {set absent 1}}\nproc run {} {Make}\nproc go {} {run; puts $absent}\ngo")
add("s3098_nested_setter_chain", "3098", "package require tcltest\nproc Inner {} {uplevel 2 {set absent 1}}\nproc Make {} {Inner}\nproc go {} {Make; puts $absent}\ngo")
add("s3098_wrapper_pass_script", "3098", "package require tcltest\nproc Run {script} {uplevel 1 $script}\nproc go {} {Run {set absent 1}; puts $absent}\ngo")
add("s3098_wrapper_pass_script_top", "3098", "package require tcltest\nproc Run {script} {uplevel 1 $script}\nRun {set absent 1}\nputs $absent")
add("s3098_wrapper_pass_script_noop", "3098", "package require tcltest\nproc Run {script} {uplevel 1 $script}\nRun {set other 1}\nputs $absent")
add("s3098_eval_arg_local", "3098", "package require tcltest\nproc Run {args} {eval $args}\nRun set absent 1\nputs $absent")
add("s3098_eval_arg_local_inproc", "3098", "package require tcltest\nproc Run {args} {eval $args}\nproc go {} {Run set absent 1; puts $absent}\ngo")
add("s3098_catch_setter_body", "3098", "package require tcltest\nproc Make {} {catch {uplevel 1 {set absent 1}}}\nMake\nputs $absent")
add("s3098_setter_in_cond_body", "3098", "package require tcltest\nproc Make {f} {if {$f} {uplevel 1 {set absent 1}}}\nMake 0\nputs $absent")
add("s3098_setter_in_cond_body_true", "3098", "package require tcltest\nproc Make {f} {if {$f} {uplevel 1 {set absent 1}}}\nMake 1\nputs $absent")
add("s3098_ns_proc_setter", "3098", "package require tcltest\nnamespace eval ns {proc Make {} {uplevel 1 {set absent 1}}}\nns::Make\nputs $absent")
add("s3098_ns_import_setter", "3098", "package require tcltest\nnamespace eval ns {proc Make {} {uplevel 1 {set absent 1}}; namespace export Make}\nnamespace import ns::*\nMake\nputs $absent")
add("s3098_ns_import_setter_never", "3098", "package require tcltest\nnamespace eval ns {proc Make {} {uplevel 1 {set absent 1}}; namespace export Make}\nnamespace import ns::*\nputs $absent")
add("s3098_ensemble", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set absent 1}}\nnamespace ensemble create -command E -map {m Make}\nE m\nputs $absent")
add("s3098_ensemble_never", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set absent 1}}\nnamespace ensemble create -command E -map {m Make}\nputs $absent")
add("s3098_interp_eval_slave", "3098", "package require tcltest\nproc Make {} {interp eval {} {set absent 1}}\nMake\nputs $absent")
add("s3098_upvar_array", "3098", "package require tcltest\nproc Make {} {upvar 1 absent a; set a(k) 1}\nMake\nputs $absent(k)")
add("s3098_uplevel_array", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set absent(k) 1}}\nMake\nputs $absent(k)")
add("s3098_uplevel_array_wrongelem", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set absent(k) 1}}\nMake\nputs $absent(z)")
add("s3098_two_calls_same_line", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set absent 1}}\nputs [Make][set absent]")
add("s3098_cmdsubst_arg", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set absent 1}; return v}\nputs [Make]$absent")
add("s3098_read_in_same_cmd_before", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set absent 1}}\nputs \"$absent [Make]\"")
add("s3098_unset_after", "3098", "package require tcltest\nproc Make {} {uplevel 1 {set absent 1}}\nMake\nunset absent\nputs $absent")
add("s3098_eval_list_unset", "3098", "package require tcltest\nproc Make {} {uplevel 1 {unset -nocomplain absent}}\nset absent 1\nMake\nputs $absent")
add("s3098_sourced_dynamic", "3098", "package require tcltest\nproc Make {f} {source $f}\nMake /nonexistent3112\nputs $absent")
add("s3098_command_name_from_proc_arg", "3098", "package require tcltest\nproc Make {cmd} {$cmd}\nMake {set ::absent 1}\nputs $absent")
add("s3098_command_name_from_list", "3098", "package require tcltest\nproc Make {cmd args} {$cmd {*}$args}\nMake set ::absent 1\nputs $absent")
add("s3098_command_name_from_list_nopkg", "3098", "proc Make {cmd args} {$cmd {*}$args}\nMake set ::absent 1\nputs $absent")
add("s3098_command_name_from_list_nopkg_never", "3098", "proc Make {cmd args} {$cmd {*}$args}\nputs $absent")

# ---------------------------------------------------------------- tcltest ----
HDR = {
 "imp":  ("package require tcltest\nnamespace import ::tcltest::*\n", "test", "testConstraint", "customMatch", "makeFile", "viewFile", "removeFile"),
 "qual": ("package require tcltest\n", "::tcltest::test", "::tcltest::testConstraint", "::tcltest::customMatch", "::tcltest::makeFile", "::tcltest::viewFile", "::tcltest::removeFile"),
 "one":  ("package require tcltest\nnamespace import ::tcltest::test\n", "test", "::tcltest::testConstraint", "::tcltest::customMatch", "::tcltest::makeFile", "::tcltest::viewFile", "::tcltest::removeFile"),
}
TT = {}  # template name -> text using TEST CONSTR CMATCH MKFILE VIEWFILE RMFILE
def t(name, body): TT[name] = body.strip("\n")

t("body_to_body",       "TEST t1 {d} -body {set x 1} -result 1\nTEST t2 {d} -body {puts $x}")
t("setup_to_body_same", "TEST t1 {d} -setup {set x 1} -body {puts $x}")
t("setup_to_cleanup",   "TEST t1 {d} -setup {set x 1} -body {} -cleanup {puts $x}")
t("body_to_cleanup",    "TEST t1 {d} -body {set x 1} -cleanup {puts $x}")
t("setup_to_next_body", "TEST t1 {d} -setup {set x 1} -body {}\nTEST t2 {d} -body {puts $x}")
t("cleanup_to_next",    "TEST t1 {d} -body {} -cleanup {set x 1}\nTEST t2 {d} -body {puts $x}")
t("positional4",        "TEST t1 d {set x 1} 1\nTEST t2 d {puts $x} {}")
t("positional5",        "TEST t1 d {} {set x 1} 1\nTEST t2 d {} {puts $x} {}")
t("positional_mixed",   "TEST t1 d {set x 1} 1\nTEST t2 d -body {puts $x}")
t("skipped_prior",      "TEST t1 {d} -constraints nope -body {set x 1}\nTEST t2 {d} -body {puts $x}")
t("skipped_prior_setup","TEST t1 {d} -constraints nope -setup {set x 1} -body {}\nTEST t2 {d} -body {puts $x}")
t("constr_true_prior",  "CONSTR yes 1\nTEST t1 {d} -constraints yes -body {set x 1}\nTEST t2 {d} -body {puts $x}")
t("constr_false_dyn",   "CONSTR no 0\nTEST t1 {d} -constraints no -body {set x 1}\nTEST t2 {d} -body {puts $x}")
t("constr_expr",        "CONSTR yes 1\nCONSTR no 0\nTEST t1 {d} -constraints {yes no} -body {set x 1}\nTEST t2 {d} -body {puts $x}")
t("constr_skip_own",    "TEST t1 {d} -constraints nope -body {puts $x}")
t("intervening_unset",  "TEST t1 {d} -body {set x 1}\nunset x\nTEST t2 {d} -body {puts $x}")
t("intervening_unset_in_test", "TEST t1 {d} -body {set x 1}\nTEST t2 {d} -body {unset x}\nTEST t3 {d} -body {puts $x}")
t("intervening_unset_cleanup", "TEST t1 {d} -body {set x 1}\nTEST t2 {d} -body {} -cleanup {unset x}\nTEST t3 {d} -body {puts $x}")
t("intervening_set_other", "TEST t1 {d} -body {set x 1}\nset y 2\nTEST t2 {d} -body {puts $x}")
t("intervening_proc_call", "proc clobber {} {uplevel 1 {unset -nocomplain x}}\nTEST t1 {d} -body {set x 1}\nclobber\nTEST t2 {d} -body {puts $x}")
t("array_elem_prior",   "TEST t1 {d} -body {set a(1) 1}\nTEST t2 {d} -body {puts $a(1)}")
t("array_sibling",      "TEST t1 {d} -body {set a(1) 1}\nTEST t2 {d} -body {set a(2) 2}\nTEST t3 {d} -body {puts $a(1)}")
t("array_other_elem",   "TEST t1 {d} -body {set a(1) 1}\nTEST t2 {d} -body {puts $a(2)}")
t("array_unset_whole",  "TEST t1 {d} -body {set a(1) 1}\nTEST t2 {d} -body {unset a}\nTEST t3 {d} -body {puts $a(1)}")
t("array_unset_cmd",    "TEST t1 {d} -body {set a(1) 1}\nTEST t2 {d} -body {array unset a}\nTEST t3 {d} -body {puts $a(1)}")
t("array_unset_elem",   "TEST t1 {d} -body {set a(1) 1}\nTEST t2 {d} -body {unset a(1)}\nTEST t3 {d} -body {puts $a(1)}")
t("array_unset_sibling_elem", "TEST t1 {d} -body {set a(1) 1; set a(2) 2}\nTEST t2 {d} -body {unset a(2)}\nTEST t3 {d} -body {puts $a(1)}")
t("array_set_cmd",      "TEST t1 {d} -body {array set a {1 one}}\nTEST t2 {d} -body {puts $a(1)}")
t("array_whole_scalar_read", "TEST t1 {d} -body {set a(1) 1}\nTEST t2 {d} -body {puts $a}")
t("array_var_idx",      "TEST t1 {d} -body {set a(1) 1}\nTEST t2 {d} -body {set k 1; puts $a($k)}")
t("array_toplevel_unset","TEST t1 {d} -body {set a(1) 1}\nunset a\nTEST t2 {d} -body {puts $a(1)}")
t("body_err_after_set", "TEST t1 {d} -body {set x 1; error boom} -returnCodes error -result boom\nTEST t2 {d} -body {puts $x}")
t("body_err_before_set","TEST t1 {d} -body {error boom; set x 1} -returnCodes error -result boom\nTEST t2 {d} -body {puts $x}")
t("match_glob",         "TEST t1 {d} -body {set x 1; set x} -match glob -result *\nTEST t2 {d} -body {puts $x}")
t("match_regexp",       "TEST t1 {d} -body {set x abc} -match regexp -result {^a}\nTEST t2 {d} -body {puts $x}")
t("match_custom",       "proc mine {e a} {expr {$e eq $a}}\nCMATCH mine mine\nTEST t1 {d} -body {set x 1} -match mine -result 1\nTEST t2 {d} -body {puts $x}")
t("match_custom_read",  "proc mine {e a} {expr {$e eq $a}}\nCMATCH mine mine\nTEST t1 {d} -body {puts $x} -match mine -result 1")
t("result_eager_set",   "set r 5\nTEST t1 {d} -body {set x 5} -result $r")
t("result_eager_unset", "TEST t1 {d} -body {set x 5} -result $r")
t("name_eager_set",     "set n 5\nTEST t$n {d} -body {}")
t("name_eager_unset",   "TEST t$n {d} -body {}")
t("desc_eager_set",     "set n 5\nTEST t1 \"d $n\" -body {}")
t("desc_eager_unset",   "TEST t1 \"d $n\" -body {}")
t("constraints_eager_set", "set c yes\nCONSTR yes 1\nTEST t1 {d} -constraints $c -body {}")
t("constraints_eager_unset", "TEST t1 {d} -constraints $c -body {}")
t("body_dq_set",        "set x 1\nTEST t1 {d} -body \"puts $x\"")
t("body_dq_unset",      "TEST t1 {d} -body \"puts $x\"\nset x 1")
t("body_dq_unset_never","TEST t1 {d} -body \"puts $x\"")
t("opt_eager_returncodes", "set rc error\nTEST t1 {d} -body {error x} -returnCodes $rc -result x")
t("opt_eager_output",   "set o {}\nTEST t1 {d} -body {} -output $o")
t("opt_eager_output_unset", "TEST t1 {d} -body {} -output $o")
t("foreach_name",       "foreach i {1 2} {\n    TEST t$i {d} -body {}\n}")
t("foreach_desc",       "foreach i {1 2} {\n    TEST t$i \"case $i\" -body {}\n}")
t("foreach_result",     "foreach i {1 2} {\n    TEST t$i {d} -body {expr 1} -result $i\n}")
t("foreach_constraints","foreach i {1 2} {\n    TEST t$i {d} -constraints $i -body {}\n}")
t("foreach_pairs",      "foreach {a b} {1 2 3 4} {\n    TEST t$a {d} -body {} -result $b\n}")
t("foreach_body_read",  "foreach i {1 2} {\n    TEST t$i {d} -body {puts $i}\n}")
t("foreach_body_dq",    "foreach i {1 2} {\n    TEST t$i {d} -body \"puts $i\"\n}")
t("foreach_inner_read_unset", "foreach i {1 2} {\n    TEST t$i {d} -body {puts $nope}\n}")
t("foreach_unset_eager","foreach i {1 2} {\n    TEST t$j {d} -body {}\n}")
t("foreach_after_loop_read", "foreach i {1 2} {\n    TEST t$i {d} -body {}\n}\nputs $i")
t("for_loop",           "for {set i 0} {$i < 2} {incr i} {\n    TEST t$i {d} -body {}\n}")
t("while_loop",         "set i 0\nwhile {$i < 2} {\n    TEST t$i {d} -body {}\n    incr i\n}")
t("proc_arg",           "proc run {n} {\n    TEST t$n {d} -body {}\n}\nrun 1")
t("proc_local",         "proc run {} {\n    set n 5\n    TEST t$n {d} -body {}\n}\nrun")
t("proc_local_unset",   "proc run {} {\n    TEST t$n {d} -body {}\n}\nrun")
t("proc_cross_test",    "proc run {} {\n    TEST t1 {d} -body {set x 1}\n    TEST t2 {d} -body {puts $x}\n}\nrun")
t("proc_cross_test_unset","proc run {} {\n    TEST t2 {d} -body {puts $x}\n}\nrun")
t("proc_set_after_test","proc run {} {\n    TEST t1 {d} -body {puts $x}\n    set x 1\n}\nrun")
t("proc_foreach_nested","proc run {} {\n    foreach i {1 2} {\n        foreach j {a b} {\n            TEST t$i$j {d} -body {}\n        }\n    }\n}\nrun")
t("if_true_test",       "set n 1\nif {$n} {\n    TEST t$n {d} -body {}\n}")
t("if_set_after_test",  "if {1} {\n    TEST t1 {d} -body {puts $x}\n}\nset x 1")
t("catch_test",         "set n 1\ncatch {TEST t$n {d} -body {}}")
t("catch_cross",        "catch {TEST t1 {d} -body {set x 1}}\nTEST t2 {d} -body {puts $x}")
t("nsproc_test",        "namespace eval ns {\n    set n 1\n    TEST t$n {d} -body {}\n}")
t("nsproc_cross",       "namespace eval ns {\n    TEST t1 {d} -body {variable v; set v 1}\n    TEST t2 {d} -body {variable v; puts $v}\n}")
t("set_after_test",     "TEST t1 {d} -body {puts $x}\nset x 1")
t("set_after_test_setup","TEST t1 {d} -setup {puts $x} -body {}\nset x 1")
t("set_after_test_cleanup","TEST t1 {d} -body {} -cleanup {puts $x}\nset x 1")
t("set_after_test_result","TEST t1 {d} -body {} -result $x\nset x 1")
t("lappend_after_test", "TEST t1 {d} -body {puts $x}\nlappend x 1")
t("append_after_test",  "TEST t1 {d} -body {puts $x}\nappend x 1")
t("array_set_after_test","TEST t1 {d} -body {puts $a(1)}\narray set a {1 one}")
t("elem_set_after_test","TEST t1 {d} -body {puts $a(1)}\nset a(1) 1")
t("regexp_after_test",  "TEST t1 {d} -body {puts $m}\nregexp {a} a m")
t("test_read_then_test_set", "TEST t1 {d} -body {puts $x}\nTEST t2 {d} -body {set x 1}")
t("read_after_set_ok",  "set x 1\nTEST t1 {d} -body {puts $x}")
t("read_before_set_toplevel", "puts $x\nTEST t1 {d} -body {}\nset x 1")
t("body_reads_other",   "TEST t1 {d} -body {set y 1}\nTEST t2 {d} -body {puts $x}")
t("regexp_same_body",   "TEST t1 {d} -body {regexp {a} a m; puts $m}")
t("regexp_setup_body",  "TEST t1 {d} -setup {regexp {a} a m} -body {puts $m}")
t("regexp_body_cleanup","TEST t1 {d} -body {regexp {a} a m} -cleanup {puts $m}")
t("regexp_cross_test",  "TEST t1 {d} -body {regexp {a} a m}\nTEST t2 {d} -body {puts $m}")
t("regexp_submatch",    "TEST t1 {d} -body {regexp {(a)(b)} ab all s1 s2; puts $s2}")
t("regexp_unmatched",   "TEST t1 {d} -body {regexp {z} a m; puts $m}")
t("regexp_unmatched_sub","TEST t1 {d} -body {regexp {a|(z)} a m s; puts $s}")
t("regexp_inline",      "TEST t1 {d} -body {set l [regexp -inline {a} a]; puts $l}")
t("regexp_inline_m",    "TEST t1 {d} -body {regexp -inline {a} a m; puts $m}")
t("regexp_indices",     "TEST t1 {d} -body {regexp -indices {a} a m; puts $m}")
t("regexp_all_m",       "TEST t1 {d} -body {regexp -all {a} aaa cnt; puts $cnt}")
t("regexp_dash_dash",   "TEST t1 {d} -body {regexp -- {a} a m; puts $m}")
t("regexp_wrong_var",   "TEST t1 {d} -body {regexp {a} a m; puts $q}")
t("regexp_array_out",   "TEST t1 {d} -body {regexp {a} a m(1); puts $m(1)}")
t("regexp_array_out_other","TEST t1 {d} -body {regexp {a} a m(1); puts $m(2)}")
t("regexp_array_out_whole","TEST t1 {d} -body {regexp {a} a m(1); puts $m}")
t("regexp_scalar_then_elem","TEST t1 {d} -body {regexp {a} a m; puts $m(1)}")
t("regexp_in_proc",     "proc run {} {\n    TEST t1 {d} -body {regexp {a} a m; puts $m}\n}\nrun")
t("scan_same_body",     "TEST t1 {d} -body {scan 12 %d n; puts $n}")
t("scan_setup_body",    "TEST t1 {d} -setup {scan 12 %d n} -body {puts $n}")
t("scan_fail",          "TEST t1 {d} -body {scan x %d n; puts $n}")
t("scan_cross",         "TEST t1 {d} -body {scan 12 %d n}\nTEST t2 {d} -body {puts $n}")
t("scan_two",           "TEST t1 {d} -body {scan {1 2} {%d %d} a b; puts $b}")
t("scan_partial",       "TEST t1 {d} -body {scan {1 x} {%d %d} a b; puts $b}")
t("bscan_same",         "TEST t1 {d} -body {binary scan \\x01 c n; puts $n}")
t("bscan_setup",        "TEST t1 {d} -setup {binary scan \\x01 c n} -body {puts $n}")
t("bscan_cross",        "TEST t1 {d} -body {binary scan \\x01 c n}\nTEST t2 {d} -body {puts $n}")
t("dict_for_same",      "TEST t1 {d} -body {dict for {k v} {a 1} {}; puts $k}")
t("dict_for_empty",     "TEST t1 {d} -body {dict for {k v} {} {}; puts $k}")
t("dict_for_var_empty", "set d {}\nTEST t1 {d} -body {dict for {k v} $d {}; puts $k}")
t("dict_for_body_use",  "TEST t1 {d} -body {dict for {k v} {a 1} {puts $k=$v}}")
t("dict_for_cleanup",   "TEST t1 {d} -body {dict for {k v} {a 1} {}} -cleanup {puts $v}")
t("dict_for_setup",     "TEST t1 {d} -setup {dict for {k v} {a 1} {}} -body {puts $v}")
t("dict_set_cross",     "TEST t1 {d} -body {dict set d a 1}\nTEST t2 {d} -body {puts [dict get $d a]}")
t("dict_set_unset_read","TEST t2 {d} -body {puts [dict get $d a]}")
t("dict_create_cross",  "TEST t1 {d} -body {set d [dict create a 1]}\nTEST t2 {d} -body {dict for {k v} $d {puts $k}}")
t("dict_lappend_cross", "TEST t1 {d} -body {dict lappend d a 1}\nTEST t2 {d} -body {puts $d}")
t("dict_with",          "TEST t1 {d} -body {set d {a 1}; dict with d {puts $a}}")
t("dict_with_after",    "TEST t1 {d} -body {set d {a 1}; dict with d {}; puts $a}")
t("dict_update",        "TEST t1 {d} -body {set d {a 1}; dict update d a v {}; puts $v}")
t("lassign_body",       "TEST t1 {d} -body {lassign {1 2} p q; puts $q}")
t("lassign_cross",      "TEST t1 {d} -body {lassign {1 2} p q}\nTEST t2 {d} -body {puts $q}")
t("foreach_body_out",   "TEST t1 {d} -body {foreach e {a b} {}; puts $e}")
t("foreach_body_out_empty","TEST t1 {d} -body {foreach e {} {}; puts $e}")
t("incr_body",          "TEST t1 {d} -body {set n 0; incr n}\nTEST t2 {d} -body {puts $n}")
t("incr_unset",         "TEST t1 {d} -body {incr n}")
t("append_body",        "TEST t1 {d} -body {append s a}\nTEST t2 {d} -body {puts $s}")
t("lappend_body",       "TEST t1 {d} -body {lappend l a}\nTEST t2 {d} -body {puts $l}")
t("upvar_body",         "set g 1\nTEST t1 {d} -body {upvar 0 g y; puts $y}")
t("upvar_unset_target", "TEST t1 {d} -body {upvar 0 g y; puts $y}")
t("upvar_set_through",  "TEST t1 {d} -body {upvar 0 g y; set y 1}\nTEST t2 {d} -body {puts $g}")
t("upvar_set_through_up","TEST t1 {d} -body {upvar #0 g y; set y 1}\nTEST t2 {d} -body {puts $g}")
t("upvar_chain",        "TEST t1 {d} -body {upvar 0 g y; upvar 0 y z; set z 1}\nTEST t2 {d} -body {puts $g}")
t("upvar_array",        "TEST t1 {d} -body {upvar 0 arr a; set a(1) 1}\nTEST t2 {d} -body {puts $arr(1)}")
t("upvar_proc",         "proc run {} {\n    TEST t1 {d} -body {upvar 1 loc y; set y 1}\n    TEST t2 {d} -body {puts $loc}\n}\nrun")
t("global_in_body",     "TEST t1 {d} -body {global gg; set gg 1}\nTEST t2 {d} -body {puts $gg}")
t("global_in_body_proc","proc run {} {\n    TEST t1 {d} -body {global gg; set gg 1}\n    TEST t2 {d} -body {global gg; puts $gg}\n}\nrun")
t("variable_in_body",   "TEST t1 {d} -body {variable vv; set vv 1}\nTEST t2 {d} -body {variable vv; puts $vv}")
t("uplevel_in_body",    "TEST t1 {d} -body {uplevel 1 {set x 1}}\nTEST t2 {d} -body {puts $x}")
t("eval_in_body",       "TEST t1 {d} -body {eval {set x 1}}\nTEST t2 {d} -body {puts $x}")
t("eval_computed_body", "TEST t1 {d} -body {set c set; $c x 1}\nTEST t2 {d} -body {puts $x}")
t("setvar_name_indirect","TEST t1 {d} -body {set n x; set $n 1}\nTEST t2 {d} -body {puts $x}")
t("info_exists_guard",  "TEST t1 {d} -body {if {[info exists x]} {puts $x}}")
t("unset_nocomplain",   "TEST t1 {d} -body {unset -nocomplain x; puts $x}")
t("catch_read",         "TEST t1 {d} -body {catch {puts $x}}")
t("catch_read_set",     "TEST t1 {d} -body {catch {set x 1}; puts $x}")
t("if_set_body",        "TEST t1 {d} -body {if {[llength $::argv] > 5} {set x 1}; puts $x}")
t("if_set_body_true",   "TEST t1 {d} -body {if {1} {set x 1}; puts $x}")
t("if_cross_set",       "TEST t1 {d} -body {if {[llength $::argv] > 5} {set x 1}}\nTEST t2 {d} -body {puts $x}")
t("setup_conditional",  "TEST t1 {d} -setup {if {[llength $::argv] > 5} {set x 1}} -body {puts $x}")
t("makefile_viewfile",  "set f [MKFILE hello f3112.txt]\nTEST t1 {d} -body {VIEWFILE f3112.txt} -result hello\nRMFILE f3112.txt")
t("makefile_read_unset","set f [MKFILE hello f3112.txt]\nTEST t1 {d} -body {VIEWFILE $g} -result hello\nRMFILE f3112.txt")
t("makefile_in_setup",  "TEST t1 {d} -setup {set f [MKFILE hello f3112.txt]} -body {VIEWFILE f3112.txt} -cleanup {RMFILE f3112.txt; puts $f} -result hello")
t("makefile_cross",     "TEST t1 {d} -setup {set f [MKFILE hello f3112.txt]} -body {}\nTEST t2 {d} -body {VIEWFILE f3112.txt; puts $f} -cleanup {RMFILE f3112.txt}")
t("makefile_dir",       "set d [MKFILE {} d3112.txt]\nTEST t1 {d} -body {file exists $d} -result 1\nRMFILE d3112.txt")
t("setup_across_tests", "TEST t1 {d} -setup {set data {}} -body {lappend data 1} -cleanup {unset data}\nTEST t2 {d} -body {puts $data}")
t("setup_across_tests_ok","TEST t1 {d} -setup {set data {}} -body {lappend data 1}\nTEST t2 {d} -body {puts $data}")
t("setup_across_cleanup_unset","TEST t1 {d} -setup {set data {}} -body {} -cleanup {unset data}\nTEST t2 {d} -setup {lappend data 1} -body {puts $data}")
t("cleanup_read_skipped","CONSTR no 0\nTEST t1 {d} -constraints no -setup {set x 1} -body {} -cleanup {puts $x}\nTEST t2 {d} -body {puts $x}")
t("testconstraint_def_read", "CONSTR hasx [info exists x]\nTEST t1 {d} -constraints hasx -body {puts $x}")
t("testconstraint_def_unset", "CONSTR hasx $nope\nTEST t1 {d} -constraints hasx -body {}")
t("same_name_twice",    "TEST t1 {d} -body {set x 1}\nTEST t1 {d} -body {puts $x}")
t("three_chain",        "TEST t1 {d} -body {set x 1}\nTEST t2 {d} -body {set y $x}\nTEST t3 {d} -body {puts $y$x}")
t("three_chain_gap",    "TEST t1 {d} -body {set x 1}\nputs hi\nTEST t2 {d} -body {puts $x}")
t("three_chain_block",  "TEST t1 {d} -body {set x 1}\nif {[llength $::argv] > 5} {puts hi}\nTEST t2 {d} -body {puts $x}")
t("three_chain_loopback","foreach i {1 2} {\n    TEST t$i {d} -body {puts $x}\n    TEST u$i {d} -body {set x 1}\n}")
t("body_dollar_brace",  "TEST t1 {d} -body {set x 1}\nTEST t2 {d} -body {puts ${x}}")
t("body_in_list_arg",   "TEST t1 {d} -body {set x 1}\nset opts [list -body {puts $x}]\nTEST t2 {d} {*}$opts")
t("test_args_list",     "set opts {-body {puts $x}}\nTEST t1 {d} {*}$opts")
t("body_via_var",       "set b {puts $x}\nTEST t1 {d} -body $b")
t("body_via_var_set",   "set x 1\nset b {puts $x}\nTEST t1 {d} -body $b")
t("computed_body",      "TEST t1 {d} -body [list puts $x]")
t("computed_body_set",  "set x 1\nTEST t1 {d} -body [list puts $x]")
t("test_in_eval",       "eval {TEST t1 {d} -body {set x 1}}\nTEST t2 {d} -body {puts $x}")
t("test_in_uplevel",    "proc rt {} {uplevel 1 {TEST t1 {d} -body {set x 1}}}\nrt\nTEST t2 {d} -body {puts $x}")
t("test_alias_name",    "interp alias {} mytest {} TEST\nmytest t1 {d} -body {set x 1}\nmytest t2 {d} -body {puts $x}")
t("test_renamed",       "rename TEST T0\nT0 t1 {d} -body {set x 1}\nT0 t2 {d} -body {puts $x}")
t("test_computed_cmd",  "set cmd TEST\n$cmd t1 {d} -body {set x 1}\n$cmd t2 {d} -body {puts $x}")
t("test_wrapper_proc",  "proc mytest {args} {uplevel 1 [list TEST {*}$args]}\nmytest t1 {d} -body {set x 1}\nmytest t2 {d} -body {puts $x}")
t("test_wrapper_proc_unset","proc mytest {args} {uplevel 1 [list TEST {*}$args]}\nmytest t2 {d} -body {puts $x}")

for h, (hdr, TEST, CONSTR, CMATCH, MKFILE, VIEWFILE, RMFILE) in HDR.items():
    for n, body in TT.items():
        src = (body.replace("TEST", TEST).replace("CONSTR", CONSTR).replace("CMATCH", CMATCH)
               .replace("MKFILE", MKFILE).replace("VIEWFILE", VIEWFILE).replace("RMFILE", RMFILE))
        add(f"tt_{n}__{h}", "tcltest", hdr + src)

# no tcltest import at all: a user-defined test proc (known #3106) and a bare test command
UD = {
 "ud_uplevel":   "proc test {n d args} {uplevel 1 [dict get $args -body]}\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "ud_uplevel_unset": "proc test {n d args} {uplevel 1 [dict get $args -body]}\ntest t2 d -body {puts $x}",
 "ud_noexec":    "proc test {n d args} {}\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "ud_eager":     "proc test {n d args} {}\nset n 1\ntest t$n d -body {}",
 "ud_eager_unset":"proc test {n d args} {}\ntest t$n d -body {}",
 "ud_set_after": "proc test {n d args} {}\ntest t1 d -body {puts $x}\nset x 1",
 "ud_regexp":    "proc test {n d args} {uplevel 1 [dict get $args -body]}\ntest t1 d -body {regexp a a m; puts $m}",
 "ud_after_pkg": "package require tcltest\nproc test {n d args} {uplevel 1 [dict get $args -body]}\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "ud_after_import": "package require tcltest\nnamespace import ::tcltest::*\nproc test {n d args} {uplevel 1 [dict get $args -body]}\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "ud_after_import_noexec": "package require tcltest\nnamespace import ::tcltest::*\nrename test {}\nproc test {n d args} {}\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "ud_in_ns":     "package require tcltest\nnamespace eval ns {proc test {n d args} {uplevel 1 [dict get $args -body]}; test t1 d -body {set x 1}; test t2 d -body {puts $x}}",
 "nopkg_test_cmd":"test t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "nopkg_test_eager":"set n 1\ntest t$n d -body {}",
 "pkg_only_noimport":"package require tcltest\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "pkg_only_noimport_eager":"package require tcltest\nset n 1\ntest t$n d -body {}",
 "import_then_forget":"package require tcltest\nnamespace import ::tcltest::*\nnamespace forget ::tcltest::*\ncatch {test t1 d -body {set x 1}}\ncatch {test t2 d -body {puts $x}}",
 "import_in_ns_call_global": "package require tcltest\nnamespace eval ns {namespace import ::tcltest::*}\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "import_in_ns_call_in_ns": "package require tcltest\nnamespace eval ns {namespace import ::tcltest::*\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}}",
 "import_force": "package require tcltest\nnamespace import -force ::tcltest::*\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "import_pattern_t": "package require tcltest\nnamespace import ::tcltest::t*\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "import_pattern_t_eager": "package require tcltest\nnamespace import ::tcltest::t*\nset n 1\ntest t$n d -body {}",
 "configure_then_test":"package require tcltest\nnamespace import ::tcltest::*\nconfigure -verbose {}\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "cleanuptests_end":"package require tcltest\nnamespace import ::tcltest::*\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}\ncleanupTests",
 "runalltests_style":"package require tcltest 2\nnamespace import ::tcltest::*\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "require_version":"package require tcltest 2.2\nnamespace import ::tcltest::*\ntest t1 d -body {set x 1}\ntest t2 d -body {puts $x}",
 "namespace_tcltest_eval":"package require tcltest\nnamespace eval ::tcltest {\n    test t1 d -body {set x 1}\n    test t2 d -body {puts $x}\n}",
}
for n, s in UD.items():
    add("tt_" + n, "tcltest", s)

json.dump({k: v[0] for k, v in fx.items()}, open(os.path.join(out, "manifest.json"), "w"), indent=0)
for k, (g, s) in fx.items():
    open(os.path.join(out, k + ".tcl"), "w").write(s)
from collections import Counter
print(len(fx), Counter(v[0] for v in fx.values()))
