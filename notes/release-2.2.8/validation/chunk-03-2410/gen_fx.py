#!/usr/bin/env python3
"""Writes fx/*.tcl (the new controls for #2410)."""
import os
B = "proc bump {n} {upvar 1 $n v; incr v}\n"
F = {}
def add(name, body, prelude=B):
    F[name] = prelude + body.strip("\n") + "\n"

# ---- write paths
add("w01-upvar2-callee", """
proc deep {n} {upvar 2 $n v; incr v}
proc mid {n} {deep $n}
set g 1
mid g
puts $g
""", "")
add("w02-upvar2-abs-in-proc", """
proc deep {n} {upvar 2 $n v; incr v}
proc mid {n} {deep $n}
proc c {} {mid ::g}
set g 1
c
puts $g
""", "")
add("w03-upvar-hash0-callee", """
proc bump0 {n} {upvar #0 $n v; incr v}
proc c {} {bump0 g}
set g 1
c
puts $g
""", "")
add("w04-uplevel-set-top", """
proc setit {n val} {uplevel 1 [list set $n $val]}
set g 1
setit g 5
puts $g
""", "")
add("w05-uplevel-set-via-proc", """
proc setit {n val} {uplevel #0 [list set $n $val]}
proc c {} {setit ::g 5}
set g 1
c
puts $g
""", "")
add("w06-global-in-helper", """
proc helper {x} {global g; incr g 10}
proc bump {n} {upvar 1 $n v; helper $n; incr v}
proc c {} {bump ::g}
set g 1
c
puts $g
""", "")
add("w07-global-helper-only", """
proc helper {n} {global g; incr g 10}
proc c {} {helper ::g}
set g 1
c
puts $g
""", "")
add("w08-upvar-chain-link-of-link", """
proc inner {n} {upvar 1 $n a; incr a 100}
proc outer {n} {upvar 1 $n b; inner b}
proc c {} {outer ::g}
set g 1
c
puts $g
""", "")
add("w09-callee-uses-set", """
proc setv {n} {upvar 1 $n v; set v 42}
proc c {} {setv ::g}
set g 1
c
puts $g
""", "")
add("w10-callee-lset", """
proc ls {n} {upvar 1 $n v; lset v 1 Z}
proc c {} {ls ::g}
set g {a b c}
c
puts $g
""", "")
add("w11-callee-regsub", """
proc rs {n} {upvar 1 $n v; regsub -all a $v X v}
proc c {} {rs ::g}
set g banana
c
puts $g
""", "")
add("w12-callee-arrayset", """
proc as {n} {upvar 1 $n v; array set v {k 9}}
proc c {} {as ::g}
array set g {k 1}
c
puts $g(k)
""", "")
add("w13-callee-foreach-var", """
proc fe {n} {upvar 1 $n v; foreach v {1 2 3} {}}
proc c {} {fe ::g}
set g 1
c
puts $g
""", "")
add("w14-callee-scan", """
proc sc {n} {upvar 1 $n v; scan 77 %d v}
proc c {} {sc ::g}
set g 1
c
puts $g
""", "")
add("w15-callee-lassign", """
proc la {n} {upvar 1 $n v; lassign {Q R} v}
proc c {} {la ::g}
set g 1
c
puts $g
""", "")

# ---- name forms
add("n01-ns-abs", """
namespace eval ns {variable g 1}
proc c {} {bump ::ns::g}
c
puts $::ns::g
""")
add("n02-ns-rel-in-nseval", """
namespace eval ns {variable g 1}
namespace eval ns {bump g; puts $g}
puts $::ns::g
""")
add("n03-ns-qualified-from-other-nseval", """
namespace eval ns {variable g 1}
namespace eval other {bump ns::g}
puts $::ns::g
""")
add("n04-ns-proc-current", """
namespace eval ns {variable g 1; proc c {} {bump [namespace current]::g}}
ns::c
puts $::ns::g
""")
add("n05-ns-proc-variable", """
namespace eval ns {variable g 1; proc c {} {variable g; bump g}}
ns::c
puts $::ns::g
""")
add("n06-array-elem-global", """
set g(x) 1
proc c {} {bump ::g(x)}
c
puts $g(x)
""")
add("n07-array-elem-a-k", """
set a(k) 1
proc c {} {bump ::a(k)}
c
puts $a(k)
""")
add("n08-array-elem-global-cmd", """
set g(x) 1
proc c {} {global g; bump g(x)}
c
puts $g(x)
""")
add("n09-array-elem-top", """
set g(x) 1
bump g(x)
puts $g(x)
""")
add("n10-link-name-in-var", """
set g 1
set n ::g
bump $n
puts $g
""")
add("n11-link-name-var-in-proc", """
proc c {} {set n ::g; bump $n}
set g 1
c
puts $g
""")
add("n12-computed-name", """
proc c {} {bump ::[set x g]}
set g 1
c
puts $g
""")
add("n13-braced-quoted-name", """
proc c {} {bump {::g}; bump "::g"}
set g 1
c
puts $g
""")
add("n14-bump-top-bare-name", """
set g 1
bump g
puts $g
""")
add("n15-ns-proc-global-qualifier", """
namespace eval ns {proc c {} {bump ::g}}
set g 1
ns::c
puts $g
""")

# ---- other write commands
add("o01-lappend", """
proc app {n v} {upvar 1 $n l; lappend l $v}
proc c {} {app ::g a}
set g {}
c
puts $g
""", "")
add("o02-append", """
proc ap {n v} {upvar 1 $n s; append s $v}
proc c {} {ap ::g xyz}
set g abc
c
puts $g
""", "")
add("o03-dict-set", """
proc dset {n k v} {upvar 1 $n d; dict set d $k $v}
proc c {} {dset ::g a 2}
set g {a 1}
c
puts $g
""", "")
add("o04-unset", """
proc kill {n} {upvar 1 $n v; unset v}
proc c {} {kill ::g}
set g 1
c
puts [info exists g]
""", "")
add("o05-unset-then-read-catch", """
proc kill {n} {upvar 1 $n v; unset v}
proc c {} {kill ::g}
set g 1
c
puts [catch {set g} m]
puts $m
""", "")

# ---- call shapes
add("c01-conditional-true", """
proc c {f} {if {$f} {bump ::g}}
set g 1
c 1
puts $g
""")
add("c02-conditional-false", """
proc c {f} {if {$f} {bump ::g}}
set g 1
c 0
puts $g
""")
add("c03-in-catch", """
proc c {} {catch {bump ::g}}
set g 1
c
puts $g
""")
add("c04-in-foreach", """
proc c {} {foreach i {1 2 3} {bump ::g}}
set g 1
c
puts $g
""")
add("c05-in-if-top", """
set g 1
if {$g == 1} {bump g}
puts $g
""")
add("c06-recursion", """
proc r {n k} {if {$k > 0} {r $n [expr {$k-1}]}; upvar 1 $n v; incr v}
proc c {} {r ::g 3}
set g 1
c
puts $g
""", "")
add("c07-apply-inline", """
set g 1
apply {{} {bump ::g}}
puts $g
""")
add("c08-apply-arg", """
set g 1
apply {{n} {bump $n}} ::g
puts $g
""")
add("c09-oo-method", """
oo::class create K {method m {} {bump ::g}}
set g 1
[K new] m
puts $g
""")
add("c10-two-links-same-global", """
proc two {a b} {upvar 1 $a x $b y; incr x; incr y}
proc c {} {two ::g ::g}
set g 1
c
puts $g
""", "")
add("c11-two-upvar-aliases", """
proc c {} {upvar #0 g x; upvar #0 g y; bump x; bump y}
set g 1
c
puts $g
""")
add("c12-callee-defined-after", """
proc c {} {bump ::g}
proc bump {n} {upvar 1 $n v; incr v}
set g 1
c
puts $g
""", "")
add("c13-wrapper-passthrough", """
proc wrap {n} {bump $n}
proc c {} {wrap ::g}
set g 1
c
puts $g
""")
add("c14-eval-call", """
proc c {} {eval bump ::g}
set g 1
c
puts $g
""")
add("c15-uplevel0-call", """
proc c {} {uplevel #0 {bump g}}
set g 1
c
puts $g
""")
add("c16-mutual-recursion", """
proc pa {n k} {upvar 1 $n v; incr v; if {$k > 0} {pb $n [expr {$k-1}]}}
proc pb {n k} {upvar 1 $n v; incr v 10; if {$k > 0} {pa $n [expr {$k-1}]}}
proc c {} {pa ::g 2}
set g 1
c
puts $g
""", "")
add("c17-multi-read-write-sequence", """
proc c {} {bump ::g}
set g 1
puts $g
c
puts $g
set g 7
c
puts $g
""")
add("c18-while-loop", """
proc c {} {set i 0; while {$i < 3} {bump ::g; incr i}}
set g 1
c
puts $g
""")
add("c19-switch-arm", """
proc c {x} {switch $x {a {bump ::g} default {}}}
set g 1
c a
puts $g
""")
add("c20-by-amount-default-arg", """
proc bump2 {n {by 1}} {upvar 1 $n v; incr v $by}
proc c {} {bump2 ::g 5; bump2 ::g}
set g 1
c
puts $g
""", "")
add("c21-trace-error-in-callee", """
proc bad {n} {upvar 1 $n v; incr v; error boom}
proc c {} {catch {bad ::g}}
set g 1
c
puts $g
""", "")
add("c22-link-two-different-globals", """
proc c {} {bump ::g; bump ::h}
set g 1
set h 10
c
puts $g,$h
""")


add("c23-param-link-literal-arg", """
proc c {n} {bump $n}
set g 1
c ::g
puts $g
""")
add("c24-foreach-names", """
proc c {} {foreach n {::g ::h} {bump $n}}
set g 1
set h 1
c
puts $g,$h
""")
add("c25-uplevel1-call", """
proc c {} {uplevel 1 {bump g}}
set g 1
c
puts $g
""")
add("c26-uplevel0-abs", """
proc c {} {uplevel #0 {bump ::g}}
set g 1
c
puts $g
""")
add("c27-cmdsubst-name", """
proc c {} {bump [lindex {::g} 0]}
set g 1
c
puts $g
""")
add("c28-var-name-top-level", """
set g 1
set n ::g
bump $n
puts $g
puts $n
""")
add("c29-wrapper-via-upvar-passthrough-2deep", """
proc w1 {n} {bump $n}
proc w2 {n} {w1 $n}
proc c {} {w2 ::g}
set g 1
c
puts $g
""")
add("w16-upvar2-from-top-bare", """
proc deep {n} {upvar 2 $n v; incr v}
proc mid {n} {deep $n}
set g 1
mid ::g
puts $g
""", "")

# ---- negatives (must keep orig behaviour; optimiser may still fire)
add("x01-read-only-callee", """
proc rd {n} {upvar 1 $n v; return $v}
proc c {} {return [rd ::g]}
set g 1
puts [c]
puts $g
""", "")
add("x02-local-unrelated", """
proc c {} {set g 5; bump g; return $g}
set g 1
puts [c]
puts $g
""")
add("x03-local-unrelated-upvar0-other", """
proc c {} {upvar #0 other x; bump x}
set g 1
set other 3
c
puts $g,$other
""")
add("x04-link-different-global-read-g", """
proc c {} {bump ::h}
set g 1
set h 1
c
puts $g,$h
""")
add("x05-callee-reads-then-ignores", """
proc peek {n} {upvar 1 $n v; set copy $v; return $copy}
set g 1
peek g
puts $g
""", "")
add("x06-global-control", """
proc c {} {global g; bump g}
set g 1
c
puts $g
""")

# ---- 8.4 / release differences
add("r01-incr-undefined-var", """
proc c {} {catch {bump ::undefd} m; return $m}
puts [c]
puts [info exists undefd]
""")
add("r02-incr-undefined-then-use", """
proc c {} {bump ::u}
catch {c} m
puts $m
puts [catch {set u} m2]
puts $m2
""")
add("r03-upvar-array-whole", """
proc fill {n} {upvar 1 $n a; set a(z) 1}
proc c {} {fill ::arr}
array set arr {y 2}
c
puts [lsort [array names arr]]
""", "")

os.makedirs("fx", exist_ok=True)
for k in os.listdir("fx"):
    os.remove(os.path.join("fx", k))
for k, v in sorted(F.items()):
    open(f"fx/{k}.tcl", "w").write(v)
print(len(F), "fixtures")
