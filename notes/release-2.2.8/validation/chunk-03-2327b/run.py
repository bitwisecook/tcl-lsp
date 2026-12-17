#!/usr/bin/env python3
"""Independent O125 (#2327) validator, fix-forward #3082 at rust c2241595.
Fixtures are generated from BODIES x TEMPLATES (plus hand-written programs),
written to fx/, then every fixture x 5 releases x 5 profiles is optimised with
the rc binary and run on the matching tclsh (orig vs optimised: stdout, stderr,
exit status). Mismatching cells are re-optimised with the pre-fix build.
Usage: run.py [--jobs N] [--only SUBSTR] [--nopre]
"""
import argparse, json, os, re, subprocess
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
BIN = "/home/user/rc/target/debug/tcl"
PRE = "/tmp/claude-0/s/252694261972/scratchpad/tcl-pre3072"
RELEASES = ["8.4", "8.5", "8.6", "9.0", "9.1"]
PROFILES = ["readability", "standard", "full", "aggressive", "default"]
SCRATCH = "/tmp/claude-0/s/252694261972/scratchpad/v2327b/run"

# BODIES: (name, body that writes (or not) x, kind)   kind: W = writes sunk x (must not sink),
# N = negative control (legal to sink; O125 expected to fire)
B = []
def b(name, body, kind="W"): B.append((name, body, kind))

# for / while / foreach / lmap / dict
b("for-init", "for {set x 5} {$x < 7} {incr x} {}")
b("for-test", "for {set i 0} {[incr x] < 5} {incr i} {}")
b("for-next", "for {set i 0} {$i < 2} {incr i; incr x} {}")
b("for-body", "for {set i 0} {$i < 2} {incr i} {incr x}")
b("for-body-nested-if", "for {set i 0} {$i < 2} {incr i} {if {$i} {incr x 10}}")
b("while-test-incr", "set i 0; while {[incr x] < 6 && $i < 3} {incr i}")
b("while-test-set", "set i 0; while {[set x 3] < 2} {incr i}")
b("while-test-expr-cmd", "set i 0; while {[expr {[incr x] < 6}]} {incr i}")
b("while-body-deep", "set i 0; while {$i < 2} {incr i; if {$i} {foreach q {1} {incr x 4}}}")
b("foreach-multi-lists-body", "foreach a {1 2} b {3 4} {set x $a$b}")
b("foreach-multi-lists-var-x", "foreach a {1 2} x {3 4} {}")
b("foreach-var-x", "foreach x {a b} {}")
b("foreach-braced-varlist-x", "foreach {x y} {1 2 3 4} {}")
b("foreach-list-subst-write", "foreach a [list [incr x] 2] {}")
b("lmap-body", "lmap v {1 2} {set x $v}", "W")
b("lmap-var-x", "lmap x {1 2} {}")
b("dict-for-vars-x", "dict for {x v} {a 1 b 2} {}")
b("dict-for-body", "dict for {k v} {a 1} {set x $v}")
b("dict-update", "set d {a 1}; dict update d a x {incr x}")
b("dict-update-empty-body", "set d {a 1}; dict update d a x {}")
b("dict-with-incr", "set d {x 5}; dict with d {incr x}")
b("dict-with-empty", "set d {x 5}; dict with d {}")
# try / catch
b("try-body", "try {set x 31} finally {}")
b("try-on-error", "try {error boom} on error {} {set x 32}")
b("try-on-error-resultvar-x", "try {error boom} on error {x} {}")
b("try-on-error-optsvar-x", "try {error boom} on error {m x} {}")
b("try-on-ok-resultvar-x", "try {expr 5} on ok {x} {}")
b("try-trap", "try {error boom {} {A B}} trap {A B} {} {set x 33}")
b("try-trap-resultvar-x", "try {error boom {} {A B}} trap {A B} {x} {}")
b("try-finally", "try {set r 1} finally {set x 34}")
b("try-finally-incr", "try {error e} on error {} {} finally {incr x}")
b("catch-body", "catch {set x 77}")
b("catch-resultvar-x", "catch {expr 5} x")
b("catch-optsvar-x", "catch {error e} r x")
b("catch-body-nested-catch", "catch {catch {incr x}}")
b("catch-body-if", "catch {if {1} {incr x}}")
b("catch-in-cond", "if {[catch {set x 55}]} {}")
# eval / uplevel / upvar
b("eval-braced", "eval {set x 8}")
b("eval-quoted", 'eval "set x 9"')
b("eval-list", "eval [list incr x]")
b("eval-built", "set cmd set; eval $cmd x 12")
b("uplevel0-braced", "uplevel 0 {set x 5}")
b("uplevel0-incr", "uplevel 0 {incr x}")
b("uplevel0-nested-eval", "uplevel 0 {eval {incr x}}")
b("upvar0-set", "upvar 0 x y; set y 5")
b("upvar0-incr", "upvar 0 x y; incr y")
b("upvar0-nested-if", "upvar 0 x y; if {1} {if {1} {set y 6}}")
b("upvar0-before-both", "upvar 0 x y; foreach q {1} {append y z}")
# lassign / scan / regexp / regsub
b("lassign-x", "lassign {1 2} x y")
b("lassign-y-x", "lassign {1 2} y x")
b("scan-x", 'scan 12 %d x')
b("scan-x-nested", 'if {1} {scan 12 %d x}')
b("regexp-matchvar-x", 'regexp {(\\d)} a1 x')
b("regexp-submatchvar-x", 'regexp {(\\d)} a1 m x')
b("regsub-resultvar-x", "regsub a abc Z x")
b("regsub-resultvar-x-while", "set i 0; while {$i < 1} {regsub a abc Z x; incr i}")
# incr / append / lappend / lset nested
b("incr-d2", "if {1} {if {1} {incr x}}")
b("incr-d3-loops", "foreach a 1 {if {1} {while {1} {incr x; break}}}")
b("append-d2", "if {1} {foreach a 1 {append x z}}")
b("append-d3", "if {1} {foreach a 1 {catch {append x z}}}")
b("lappend-d2", "if {1} {foreach a 1 {lappend x q}}")
b("lappend-d3", "if {1} {catch {foreach a 1 {lappend x q}}}")
b("lset-d2", "if {1} {foreach a 1 {lset x 0 9}}")
b("lset-d3", "if {1} {catch {while {1} {lset x 0 9; break}}}")
b("lset-direct", "lset x 0 8")
# unset
b("unset-nested", "if {1} {unset x}", "W")
b("unset-in-catch", "catch {unset x}")
b("unset-nocomplain-loop", "foreach a 1 {unset -nocomplain x}")
# nested set in list/string arg
b("set-in-puts-string", 'puts "v=[set x 4]"')
b("set-in-list-arg", "set l [list a [set x 5]]")
b("incr-in-list-arg", "set l [list a [incr x]]")
b("set-in-nested-subst", "set l [string length [set x abcd]]")
b("set-in-array-index", "set arr([incr x]) 1")
b("set-in-format", "set s [format %s [set x 3]]")
b("set-in-subst", "subst {[set x 3]}")
b("set-in-lappend-arg", "lappend l [incr x]")
b("incr-in-time", "time {incr x} 1")
b("bare-expr-incr", "expr {[incr x]}")
b("bare-expr-set", "expr {[set x 5]}")
b("bare-expr-in-while", "set i 0; while {$i < 2} {expr {[incr x]}; incr i}")
b("expr-or-cond", "set t [expr {1 || [incr x]}]")
b("expr-ternary-write", "set t [expr {$c ? [incr x] : 0}]")
# switch
b("switch-matchvar-x", "switch -regexp -matchvar x -- abc {b {}}")
b("switch-matchvar-x-nested", "if {1} {switch -regexp -matchvar x -- abc {b {puts hit}}}")
b("switch-inner-arm-write", "switch -- a {a {set x 11} default {}}")
b("switch-inner-arm-write-nested", "switch -- a {b {} default {switch -- b {b {incr x}}}}")
b("switch-inner-subject-write", "switch -- [incr x] {default {}}")
b("switch-inner-regexp-write", "switch -regexp -- ab {^a {set x 12}}")
# apply
b("apply-upvar-write", "apply {{v} {upvar 1 x y; set y $v}} 7")
b("apply-upvar-write-nested", "apply {{v} {upvar 1 x y; if {1} {incr y $v}}} 7")
b("apply-inner-frame-set", "apply {{} {set x 99}}", "N")
b("apply-inner-frame-incr", "apply {{} {set x 1; incr x}}", "N")
# if chains in the arm
b("arm-nested-if-write", "if {$c > 0} {set x 6}")
b("arm-nested-if-elseif-write", "if {$c > 5} {} elseif {[incr x] > 0} {}")
b("arm-nested-if-else-write", "if {$c < 0} {} else {set x 6}")
b("arm-if-cond-write", "if {[incr x] > 0} {}")
b("arm-if-cond-nested-expr", "if {[expr {[incr x] > 0}]} {}")
b("arm-straight-set", "set x 99")
b("arm-straight-incr", "incr x")
# negatives: sinking legal
b("neg-none", "set z 1", "N")
b("neg-other-var-incr", "set y 0; incr y", "N")
b("neg-loop-other-var", "for {set i 0} {$i < 2} {incr i} {}", "N")
b("neg-while-other-var", "set i 0; while {[incr i] < 3} {}", "N")
b("neg-foreach-other", "foreach a {1 2} {set z $a}", "N")
b("neg-catch-other", "catch {set z 1} r", "N")
b("neg-try-other", "try {set z 1} on error {m} {set w 2} finally {set v 3}", "N")
b("neg-dict-for-other", "dict for {k v} {a 1} {set z $v}", "N")
b("neg-lassign-other", "lassign {1 2} y z", "N")
b("neg-scan-other", "scan 12 %d y", "N")
b("neg-regexp-other", "regexp {(\\d)} a1 m y", "N")
b("neg-uplevel-global", "uplevel #0 {set x 5}", "N")
b("neg-upvar0-other", "set y 0; upvar 0 y w; set w 5", "N")
b("neg-eval-other", "eval {set z 8}", "N")
b("neg-switch-inner-other", "switch -- a {a {set z 1} default {}}", "N")
b("neg-expr-other", "expr {[incr q0 5]}", "N")
b("neg-incr-in-list-other", "set l [list a [incr zz]]", "N")
b("neg-nested-if-other", "if {$c > 0} {set y 6}", "N")

USE = 'puts "x=$x"'
# TEMPLATES: wrap body + use of x.
TEMPLATES = {
    "if": "proc p {c} {\n  set x [expr {$c*2}]\n  if {$c} {\n    %(B)s\n    %(U)s\n  } else {\n    puts none\n  }\n}\n",
    "sw": "proc p {c} {\n  set x [expr {$c*2}]\n  switch -- $c {\n    1 {\n      %(B)s\n      %(U)s\n    }\n    5 { puts five }\n    default { puts none }\n  }\n}\n",
    "elif": "proc p {c} {\n  set x [expr {$c*2}]\n  if {$c == 5} {\n    puts five\n  } elseif {$c} {\n    %(B)s\n    %(U)s\n  } else {\n    puts none\n  }\n}\n",
    "nest": "proc p {c} {\n  set x [expr {$c*2}]\n  if {$c} {\n    if {$c > 0} {\n      %(B)s\n    }\n    %(U)s\n  } else {\n    puts none\n  }\n}\n",
}
DRV = "foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}\n"
# Which bodies get which templates: all get "if"; first 45-ish W bodies also sw; every 3rd elif; every 4th nest.
FX = []
for i, (name, body, kind) in enumerate(B):
    use = USE
    if name.startswith("unset"):
        use = 'puts "e=[info exists x]"'
    ts = ["if"]
    if i % 3 == 1: ts.append("sw")
    if i % 5 == 0: ts.append("elif")
    if i % 7 == 0: ts.append("nest")
    for t in ts:
        FX.append(dict(name=f"{name}.{t}", kind=kind,
                       src=TEMPLATES[t] % dict(B=body, U=use) + DRV))
# an unset variant where x is read via info exists, plus hand-written programs
def hand(name, src, kind="W"): FX.append(dict(name="hand-" + name, kind=kind, src=src.strip() + "\n"))
hand("repro-catch", "proc p {c} {set x [expr {$c*2}]; if {$c} {catch {set x 77}; puts $x} else {puts none}}; p 1")
hand("repro-catch-p0", "proc p {c} {set x [expr {$c*2}]; if {$c} {catch {set x 77}; puts $x} else {puts none}}; p 0; p 1")
hand("switch-arms-two-use", """
proc p {c} {
  set x [expr {$c*2}]
  switch -- $c {
    1 { catch {incr x}; puts "a$x" }
    2 { puts "b$x" }
    default { puts none }
  }
}
foreach a {0 1 2} {p $a}""")
hand("sink-two-arms-one-writes", """
proc p {c} {
  set x [expr {$c*2}]
  if {$c == 1} { foreach q 1 {set x 50}; puts "a$x" } elseif {$c == 2} { puts "b$x" } else { puts none }
}
foreach a {0 1 2} {p $a}""")
hand("while-loop-uses-x-in-test", """
proc p {c} {
  set x [expr {$c*2}]
  if {$c} { set n 0; while {$x < 8} { incr n; incr x 3 }; puts "x=$x n=$n" } else { puts none }
}
p 0; p 1""")
hand("write-after-use-in-arm", """
proc p {c} {
  set x [expr {$c*2}]
  if {$c} { puts "x=$x"; catch {set x 9}; puts "x=$x" } else { puts none }
}
p 0; p 1""", "N")
hand("write-in-caller-proc-call", """
proc bump {} { upvar 1 x v; incr v 100 }
proc p {c} {
  set x [expr {$c*2}]
  if {$c} { bump; puts "x=$x" } else { puts none }
}
p 0; p 1""")
hand("write-in-called-proc-other-frame", """
proc bump {} { set x 100; return $x }
proc p {c} {
  set x [expr {$c*2}]
  if {$c} { bump; puts "x=$x" } else { puts none }
}
p 0; p 1""", "N")
hand("trace-write-var", """
proc p {c} {
  set x [expr {$c*2}]
  trace add variable x read {apply {{n1 n2 op} {upvar 1 $n1 v; set v 1000}}}
  if {$c} { puts "x=$x" } else { puts none }
}
p 0; p 1""")
hand("global-x", """
set x 0
proc p {c} {
  global x
  set x [expr {$c*2}]
  if {$c} { catch {set x 77}; puts "x=$x" } else { puts none }
}
p 0; p 1; puts $x""")
hand("array-elem-write", """
proc p {c} {
  set x(a) [expr {$c*2}]
  if {$c} { catch {set x(a) 77}; puts "x=$x(a)" } else { puts none }
}
p 0; p 1""")
hand("array-elem-write-nested-loop", """
proc p {c} {
  set x(a) [expr {$c*2}]
  if {$c} { foreach q 1 {incr x(a) 5}; puts "x=$x(a)" } else { puts none }
}
p 0; p 1""")
hand("toplevel-script", """
set c 1
set x [expr {$c*2}]
if {$c} { catch {set x 77}; puts "x=$x" } else { puts none }""")
hand("two-vars-one-write", """
proc p {c} {
  set x [expr {$c*2}]
  set y [expr {$c*3}]
  if {$c} { catch {set y 5}; puts "x=$x y=$y" } else { puts none }
}
p 0; p 1""", "N")
hand("elseif-chain-write-in-cond", """
proc p {c} {
  set x [expr {$c*2}]
  if {$c == 0} { puts zero } elseif {[catch {incr x}] == 0 && $c == 1} { puts "one x=$x" } elseif {$c == 2} { puts "two x=$x" } else { puts "other x=$x" }
}
foreach a {0 1 2 3} {p $a}""")
hand("nested-if-write-then-use-deeper", """
proc p {c d} {
  set x [expr {$c*2}]
  if {$c} { if {$d} { catch {set x 9} }; if {$d} { puts "d x=$x" } else { puts "nd x=$x" } } else { puts none }
}
foreach {a d} {0 0 1 0 1 1} {p $a $d}""")
hand("write-in-switch-subject-and-arm", """
proc p {c} {
  set x [expr {$c*2}]
  switch -- $c {
    0 { puts zero }
    1 { switch -- [incr x] { 3 { puts "three" } default { puts "x=$x" } } }
    default { puts "x=$x" }
  }
}
foreach a {0 1 2} {p $a}""")

# ------------------------------------------------------------------ engine
def strip(raw):
    return "\n".join(l for l in raw.splitlines() if not l.startswith("#")) + "\n"

def opt(binary, f, rel, prof):
    cmd = [binary, "opt", "--dialect", "tcl" + rel, f]
    if prof != "default":
        cmd[2:2] = ["--profile", prof]
    return subprocess.run(cmd, capture_output=True, text=True, timeout=300)

def tcl(rel, d, fn):
    r = subprocess.run(["tclsh" + rel, fn], cwd=d, capture_output=True, text=True, timeout=60)
    return [r.stdout, r.stderr, r.returncode]

def run_pair(f, src, o, wd, rel):
    out = {}
    for v, text in (("orig", src), ("opt", strip(o.stdout))):
        d = os.path.join(wd, v); os.makedirs(d, exist_ok=True)
        open(os.path.join(d, "script.tcl"), "w").write(text)
        out[v] = tcl(rel, d, "script.tcl")
    return out

def one(fx, rel, prof, fxdir, usepre):
    f = os.path.join(fxdir, fx["name"] + ".tcl")
    wd = os.path.join(SCRATCH, fx["name"], rel, prof)
    o = opt(BIN, f, rel, prof)
    out = run_pair(f, fx["src"], o, wd, rel)
    codes = sorted(set(re.findall(r"^# (O\d+)\b", o.stdout, re.M)))
    valid = out["orig"][2] == 0 and out["orig"][1] == ""
    res = dict(name=fx["name"], kind=fx["kind"], rel=rel, prof=prof,
               match=out["orig"] == out["opt"], valid=valid, codes=codes,
               o125="O125" in codes, opt_rc=o.returncode,
               orig=out["orig"], opt=out["opt"], opt_src=strip(o.stdout))
    if not res["match"] and usepre:
        o2 = opt(PRE, f, rel, prof)
        out2 = run_pair(f, fx["src"], o2, wd + "-pre", rel)
        res["pre_match"] = out2["orig"] == out2["opt"]
        res["pre_codes"] = sorted(set(re.findall(r"^# (O\d+)\b", o2.stdout, re.M)))
    return res

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--only", default="")
    ap.add_argument("--nopre", action="store_true")
    a = ap.parse_args()
    fxdir = os.path.join(HERE, "fx"); os.makedirs(fxdir, exist_ok=True)
    for x in FX:
        open(os.path.join(fxdir, x["name"] + ".tcl"), "w").write(x["src"])
    print("fixtures", len(FX))
    jobs = [(x, r, p) for x in FX if a.only in x["name"] for r in RELEASES for p in PROFILES]
    with ThreadPoolExecutor(a.jobs) as ex:
        res = list(ex.map(lambda t: one(t[0], t[1], t[2], fxdir, not a.nopre), jobs))
    json.dump(dict(binary=BIN, binary_mtime=os.path.getmtime(BIN), pre=PRE,
                   fixtures=len(FX), results=res),
              open(os.path.join(HERE, "results.json"), "w"), indent=1)
    bad = [r for r in res if not r["match"]]
    print("cells", len(res), "mismatch", len(bad), "O125-fired", sum(r["o125"] for r in res))
    for r in bad[:80]:
        print("  MISMATCH", r["name"], r["rel"], r["prof"], "pre_match=", r.get("pre_match"))

if __name__ == "__main__":
    main()
