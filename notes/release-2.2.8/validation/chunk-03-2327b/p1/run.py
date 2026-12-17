#!/usr/bin/env python3
"""Chunk-03 validator: O126 (#2952/C217) and O125 (#2327) differential checks.

For every fixture x Tcl release x profile: optimise with the rc binary, run the
original and the rewritten source on the matching tclsh, compare stdout,
stderr and exit status, and check the expected rewrite / non-rewrite.
Usage: run.py [--jobs N] [--only SUBSTR]
"""
import argparse, json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
BIN = "/home/user/rc/target/debug/tcl"
RELEASES = ["8.4", "8.5", "8.6", "9.0", "9.1"]
PROFILES = ["readability", "standard", "full", "aggressive", "default"]
OPT_PROFILES = ["full", "aggressive", "default"]  # where O125/O126 are enabled (verified)

def call(name, args, body):
    return body

# Each fixture: item, name, source, expect.
#   expect: list of (kind, text) checked on rewritten source (comments stripped)
#   kinds: "gone"   text must NOT remain (legal rewrite must happen)
#          "kept"   text must remain
#   codes: {"O126": True} -> optimiser note must (True) appear in OPT_PROFILES full/aggressive
FX = []
def fx(item, name, src, gone=(), kept=(), codes=None, note=""):
    FX.append(dict(item=item, name=name, src=src.strip() + "\n", gone=list(gone),
                   kept=list(kept), codes=codes or {}, note=note))

DRV = """
foreach args {%s} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
"""

# ---------------------------------------------------------------- #2952
I = "2952"
fx(I, "incr-scalar", """
proc p {name} { set n 40; incr $name; return $n }""" + DRV % "{n} {m}")
fx(I, "incr-array", """
proc p {name k} { set a(k) 40; set a(j) 1; incr ${name}($k); return [list $a(k) $a(j)] }""" + DRV % "{a k} {a j} {b k}")
fx(I, "append-scalar", """
proc p {name} { set s x; append $name y; return $s }""" + DRV % "{s} {t}")
fx(I, "append-array", """
proc p {name k} { set a(k) x; append ${name}($k) y; return $a(k) }""" + DRV % "{a k} {a j} {b k}")
fx(I, "lappend-scalar", """
proc p {name} { set l {a}; lappend $name b; return $l }""" + DRV % "{l} {m}")
fx(I, "lappend-array", """
proc p {name k} { set a(k) {a}; lappend ${name}($k) b; return $a(k) }""" + DRV % "{a k} {b k}")
fx(I, "lset-scalar", """
proc p {name} { set l {a b c}; lset $name 1 Z; return $l }""" + DRV % "{l} {m}")
fx(I, "lset-array", """
proc p {name k} { set a(k) {a b c}; lset ${name}($k) 1 Z; return $a(k) }""" + DRV % "{a k} {b k}")
fx(I, "dict-incr-scalar", """
proc p {name} { set d {k 1}; dict incr $name k; return $d }""" + DRV % "{d} {e}")
fx(I, "dict-set-scalar", """
proc p {name} { set d {k 1}; dict set $name k 2; return $d }""" + DRV % "{d} {e}")
fx(I, "dict-lappend-scalar", """
proc p {name} { set d {k {a}}; dict lappend $name k b; return $d }""" + DRV % "{d} {e}")
fx(I, "dict-append-scalar", """
proc p {name} { set d {k a}; dict append $name k b; return $d }""" + DRV % "{d} {e}")
fx(I, "dict-incr-array", """
proc p {name k} { set a(k) {z 1}; dict incr ${name}($k) z; return $a(k) }""" + DRV % "{a k} {b k}")
fx(I, "dict-set-array", """
proc p {name k} { set a(k) {z 1}; dict set ${name}($k) z 9; return $a(k) }""" + DRV % "{a k} {b k}")
fx(I, "dict-lappend-array", """
proc p {name k} { set a(k) {z {q}}; dict lappend ${name}($k) z r; return $a(k) }""" + DRV % "{a k} {b k}")
fx(I, "dict-append-array", """
proc p {name k} { set a(k) {z q}; dict append ${name}($k) z r; return $a(k) }""" + DRV % "{a k} {b k}")
fx(I, "name-is-literal-local", """
proc p {} { set n 40; set name n; incr $name; return $n }
puts [p]""")
fx(I, "name-differs-from-local", """
proc p {} { set n 40; set o 1; set name o; incr $name; return [list $n $o] }
puts [p]""")
fx(I, "global-computed", """
proc p {name} { global g; set g 40; incr $name; return $g }""" + DRV % "{g} {h}")
fx(I, "global-qualified-computed", """
set ::g 40
proc p {name} { set ::g 40; incr $name; return $::g }""" + DRV % "{::g} {g} {::h}")
fx(I, "upvar-alias-computed", """
proc p {name} { set n 40; upvar 0 n alias; incr $name; return $n }""" + DRV % "{alias} {n} {zz}")
fx(I, "upvar-computed-caller", """
proc bump {name} { upvar 1 $name v; incr v }
proc p {} { set n 40; bump n; return $n }
puts [p]""")
fx(I, "toplevel-computed", """
set n 40; set name n
incr $name
puts $n
set a(k) 5; set an a
append ${an}(k) z
puts $a(k)""")
fx(I, "stored-in-array-via-global-name", """
proc p {name} { set a(k) 40; set a(j) 2; incr ${name}(j); return [array get a] }""" + DRV % "{a} {b}")
fx(I, "control-overwritten-literal", """
proc p {name} { set n 40; set n 2; incr $name; return $n }""" + DRV % "{n} {m}",
   gone=["set n 40"], note="first store is overwritten unread by a literal write before the RMW; but computed name may read n...")
fx(I, "control-overwritten-no-computed", """
proc p {} { set n 40; set n 2; return $n }
puts [p]""", gone=["set n 40"], note="plain dead store; must be removed")
fx(I, "control-computed-in-other-proc", """
proc q {name} { upvar 0 $name v; incr v }
proc p {} { set n 40; set n 2; return $n }
set z 1; q z
puts [list [p] $z]""", gone=["set n 40"], note="computed RMW in other proc must not block dead-store removal here")
fx(I, "control-literal-write-between", """
proc p {name} { set n 40; set n 7; incr $name; return $n }""" + DRV % "{n} {m}",
   note="literal incr between: observation only")
fx(I, "control-computed-before-store", """
proc p {name} { incr $name; set n 40; set n 2; return $n }""" + DRV % "{n} {m}",
   gone=["set n 40"], note="computed RMW BEFORE the dead store: store still dead")
fx(I, "control-array-dead-store", """
proc p {name} { set a(k) 1; set a(k) 2; set c 0; return [list $a(k) $c] }""" + DRV % "{a} {b}",
   gone=["set a(k) 1"], note="no computed access at all")

# ---------------------------------------------------------------- #2327
I = "2327"
X = "set x [expr {$c*2}]"
XS = "set x [expr {$c == \"q\"}]"
fx(I, "while-body-write", """
proc p {c} { %s; if {$c} { set i 0; while {$i < 1} { incr i; set x 99 }; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "while-cond-write", """
proc p {c} { %s; if {$c} { set i 0; while {[incr x] < 5} { incr i }; puts "x=$x i=$i" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "foreach-body-write", """
proc p {c} { %s; if {$c} { foreach v {a b} { set x $v }; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "for-body-write", """
proc p {c} { %s; if {$c} { for {set i 0} {$i < 3} {incr i} { incr x }; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "for-start-write", """
proc p {c} { %s; if {$c} { for {set x 7} {$x < 9} {incr x} { }; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "catch-body-write", """
proc p {c} { %s; if {$c} { catch {set x 77}; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "catch-cond-write", """
proc p {c} { %s; if {[catch {set x 55}] || $c} { puts "x=$x" } else { puts "x=$x else" } }""" % X + DRV % "{0} {1}")
fx(I, "catch-error-after-write", """
proc p {c} { %s; if {$c} { catch {set x 5; error boom} m; puts "x=$x $m" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "try-body-write", """
proc p {c} { %s; if {$c} { try { set x 31 } finally { }; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "try-handler-write", """
proc p {c} { %s; if {$c} { try { error boom } on error {} { set x 32 }; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "try-finally-write", """
proc p {c} { %s; if {$c} { try { set r 1 } finally { set x 33 }; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "switch-nested-arm-write", """
proc p {c d} { %s; switch -- $c { a { switch -- $d { p { set x 11 } default { } }; puts "x=$x" } default { puts none } } }""" % XS + DRV % "{a p} {a q} {b p}")
fx(I, "switch-nested-arm-write-inner-use", """
proc p {c d} { %s; switch -- $c { a { switch -- $d { p { set x 12; puts "x=$x" } default { puts "x=$x" } } } default { puts none } } }""" % XS + DRV % "{a p} {a q} {b p}")
fx(I, "switch-regexp-arm-write", """
proc p {c} { %s; switch -regexp -- $c { ^a { set x 21; puts "x=$x" } ^b { puts "x=$x" } default { puts none } } }""" % XS + DRV % "{ab} {bb} {zz}")
fx(I, "switch-regexp-nested-write", """
proc p {c d} { %s; switch -regexp -- $c { ^a { switch -regexp -- $d { ^p { set x 22 } default { } }; puts "x=$x" } default { puts none } } }""" % XS + DRV % "{ab pq} {ab zz} {zz pq}")
fx(I, "switch-regexp-matchvar", """
proc p {c} { set m old; switch -regexp -matchvar m -- $c { b+ { puts "m=$m" } default { puts "m=$m" } } }""" + DRV % "{abbc} {zzz}")
fx(I, "switch-subject-incr", """
proc p {c} { %s; switch -- [incr x] { 1 { puts "one $x" } 3 { puts "three $x" } default { puts "other $x" } } }""" % XS + DRV % "{0} {1}")
fx(I, "switch-subject-expr-incr", """
proc p {c} { %s; switch -- [expr {[incr x] + 0}] { 1 { puts "one $x" } 3 { puts "three $x" } default { puts "other $x" } } }""" % XS + DRV % "{0} {1}")
fx(I, "if-cond-expr-incr", """
proc p {c} { %s; if {[expr {[incr x] > 1}]} { puts "big x=$x" } else { puts "small x=$x" } }""" % X + DRV % "{0} {1}")
fx(I, "if-cond-incr-direct", """
proc p {c} { %s; if {[incr x] > 1} { puts "big x=$x" } else { puts "small x=$x" } }""" % X + DRV % "{0} {1}")
fx(I, "if-cond-expr-nested-set", """
proc p {c} { %s; if {$c || [expr {[set x 41] > 0}]} { puts "x=$x" } else { puts "e x=$x" } }""" % X + DRV % "{0} {1}")
fx(I, "elseif-cond-write", """
proc p {c} { %s; if {$c == 5} { puts a } elseif {[incr x] > 100} { puts b } else { puts "x=$x" } }""" % X + DRV % "{0} {5}")
fx(I, "expr-cmd-in-arm", """
proc p {c} { %s; if {$c} { expr {[incr x] > 0}; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "arm-earlier-write-then-use", """
proc p {c} { %s; if {$c} { set x 99; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
fx(I, "arm-earlier-incr-then-use", """
proc p {c} { %s; if {$c} { incr x; puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}")
# controls: sinking is legal and expected
fx(I, "control-sink-plain", """
proc p {c} { %s; if {$c} { puts "x=$x" } else { puts none } }""" % X + DRV % "{0} {1}",
   gone=["{set x [expr {$c*2}]; if"], codes={"O125": True}, note="plain if, use only in then-arm; must sink")
fx(I, "control-sink-other-var-write", """
proc p {c} { %s; if {$c} { set y 2; puts "x=$x y=$y" } else { puts none } }""" % X + DRV % "{0} {1}",
   codes={"O125": True}, note="earlier write to a different variable must not block sinking")
fx(I, "control-sink-switch", """
proc p {c} { %s; switch -- $c { a { puts "x=$x" } default { puts none } } }""" % XS + DRV % "{a} {b}",
   codes={"O125": True}, note="switch arm use only")
fx(I, "control-sink-switch-regexp", """
proc p {c} { %s; switch -regexp -- $c { ^a { puts "x=$x" } default { puts none } } }""" % XS + DRV % "{ab} {b}",
   codes={"O125": True}, note="-regexp switch arm use only")
fx(I, "control-sink-while-other-var", """
proc p {c} { %s; if {$c} { set i 0; while {$i < 2} { incr i }; puts "x=$x i=$i" } else { puts none } }""" % X + DRV % "{0} {1}",
   codes={"O125": True}, note="loop writes only i")
fx(I, "control-sink-cond-other-var", """
proc p {c} { %s; set y 0; if {[incr y] > 0 && $c} { puts "x=$x y=$y" } else { puts none } }""" % X + DRV % "{0} {1}",
   codes={"O125": True}, note="condition writes only y")
fx(I, "control-sink-catch-other-var", """
proc p {c} { %s; if {$c} { catch {set z 1}; puts "x=$x z=$z" } else { puts none } }""" % X + DRV % "{0} {1}",
   codes={"O125": True}, note="catch writes only z")
fx(I, "control-nested-second-store", """
proc p {c d} { set v2 0; if {!$c} { puts a } else { set v2 2; if {$d} { incr v2; puts $v2 } } }""" + DRV % "{0 0} {0 1} {1 0} {1 1}",
   note="chunk witness nested-arm; observation only")

# ------------------------------------------------------------------ engine
def strip(raw):
    return "\n".join(l for l in raw.splitlines() if not l.startswith("#")) + "\n"

def codes_of(raw):
    return sorted(set(re.findall(r"^# (O\d+)\b", raw, re.M)))

def optimise(f, rel, prof):
    cmd = [BIN, "opt", "--dialect", "tcl" + rel, f]
    if prof != "default":
        cmd[2:2] = ["--profile", prof]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=300)
    return r

def tcl(rel, d, fn):
    r = subprocess.run(["tclsh" + rel, fn], cwd=d, capture_output=True, text=True, timeout=60)
    return r.stdout, r.stderr, r.returncode

def one(fixture, rel, prof, fxdir, scratch):
    item, name = fixture["item"], fixture["name"]
    f = os.path.join(fxdir, item, name + ".tcl")
    o = optimise(f, rel, prof)
    raw = o.stdout
    opt = strip(raw)
    wd = os.path.join(scratch, item, name, rel, prof)
    out = {}
    for v, text in (("orig", open(f).read()), ("opt", opt)):
        d = os.path.join(wd, v); os.makedirs(d, exist_ok=True)
        open(os.path.join(d, "script.tcl"), "w").write(text)
        out[v] = tcl(rel, d, "script.tcl")
    ok = out["orig"] == out["opt"]
    codes = codes_of(raw)
    exp = []
    if prof in OPT_PROFILES[:2] or prof == "default":
        for g in fixture["gone"]:
            if g in re.sub(r"\s+", " ", opt) : exp.append("kept-but-should-be-gone: " + g)
        for c, want in fixture["codes"].items():
            if want and c not in codes: exp.append("missing-" + c)
    return dict(item=item, name=name, rel=rel, prof=prof, match=ok, codes=codes,
                opt_rc=o.returncode, orig=out["orig"], opt=out["opt"], opt_src=opt,
                missed=exp)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--only", default="")
    ap.add_argument("--scratch", default="/tmp/claude-0/s/252694261972/scratchpad/v03b/run")
    a = ap.parse_args()
    fxdir = os.path.join(HERE, "fx")
    for fixture in FX:
        os.makedirs(os.path.join(fxdir, fixture["item"]), exist_ok=True)
        open(os.path.join(fxdir, fixture["item"], fixture["name"] + ".tcl"), "w").write(fixture["src"])
    jobs = [(x, r, p) for x in FX if a.only in x["name"] for r in RELEASES for p in PROFILES]
    with ThreadPoolExecutor(a.jobs) as ex:
        res = list(ex.map(lambda t: one(t[0], t[1], t[2], fxdir, a.scratch), jobs))
    if a.only and os.path.exists(os.path.join(HERE, "results.json")):
        old = json.load(open(os.path.join(HERE, "results.json")))["results"]
        keep = [r for r in old if a.only not in r["name"]]
        res = keep + res
    json.dump(dict(binary=BIN, binary_mtime=os.path.getmtime(BIN), results=res,
                   fixtures=[{k: v for k, v in x.items() if k != "src"} for x in FX]),
              open(os.path.join(HERE, "results.json"), "w"), indent=1)
    for item in ("2952", "2327"):
        rs = [r for r in res if r["item"] == item]
        bad = [r for r in rs if not r["match"]]
        print(item, "cells", len(rs), "mismatch", len(bad),
              "rewritten-cells", sum(1 for r in rs if r["codes"]),
              "missed-expect", sum(1 for r in rs if r["missed"]))
        for r in bad:
            print("  MISMATCH", r["name"], r["rel"], r["prof"])

if __name__ == "__main__":
    main()
