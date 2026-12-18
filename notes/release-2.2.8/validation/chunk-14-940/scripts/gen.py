#!/usr/bin/env python3
"""Generate #940 adversarial fixtures + manifest.json.  expect: clear | warn | judg"""
import json, os, sys, itertools
OUT = sys.argv[1]
fx = []   # (id, cat, expect, src, nodict84)
def add(cat, expect, src, tag, dict_=False):
    n = len([f for f in fx if f[1] == cat]) + 1
    fx.append((f"{cat}-{n:03d}-{tag}", cat, expect, src.strip("\n") + "\n", dict_))

INITS = {"brace": "{}", "dq": '""', "list": "[list]", "ne": "{a b}", "nelist": "[list a b]"}
OPS = {
 "lappend": "lappend ys $i",
 "linsert": "set ys [linsert $ys end $i]",
 "concat": "set ys [concat $ys [list $i]]",
 "lset": "lset ys 0 $i",
 "dictlappend": "dict lappend ys k $i",
}
def cond(kind, stmt):
    s = stmt
    ind = lambda t: "\n".join("        " + l for l in t.split("\n"))
    if kind == "if": return f"    if {{$i % 2}} {{\n{ind(s)}\n    }}"
    if kind == "ifelse": return f"    if {{$i > 2}} {{\n{ind(s)}\n    }} else {{\n        set other $i\n    }}"
    if kind == "ifelif": return f"    if {{$i == 1}} {{\n{ind(s)}\n    }} elseif {{$i == 4}} {{\n{ind(s)}\n    }}"
    if kind == "switch": return f"    switch -- $i {{\n        1 - 3 {{\n{ind(ind(s))}\n        }}\n        default {{}}\n    }}"
    if kind == "catch": return f"    catch {{\n{ind(s)}\n    }} err"
    if kind == "catchif": return f"    if {{![catch {{expr {{10 / ($i - 3)}}}} r]}} {{\n{ind(s)}\n    }}"
    if kind == "break": return f"    if {{$i > 3}} break\n    if {{$i % 2}} {{\n{ind(s)}\n    }}"
    if kind == "continue": return f"    if {{$i == 2}} continue\n    if {{$i % 2}} {{\n{ind(s)}\n    }}"
    if kind == "uncond": return "\n".join("    " + l for l in s.split("\n"))
    raise KeyError(kind)
def loop(kind, body):
    ind = lambda t, n: "\n".join(("    " * n + l if l else l) for l in body.split("\n")) if False else t
    b = body
    def shift(t, n): return "\n".join(("    " * n + l) for l in t.split("\n"))
    if kind == "foreach": return f"foreach i {{1 2 3 4 5}} {{\n{b}\n}}"
    if kind == "while": return f"set k 0\nwhile {{$k < 5}} {{\n    incr k\n    set i $k\n{b}\n}}"
    if kind == "for": return f"for {{set k 0}} {{$k < 5}} {{incr k}} {{\n    set i $k\n{b}\n}}"
    if kind == "nested2": return f"foreach a {{1 2}} {{\n  foreach i {{1 2 3}} {{\n{shift(b,1)}\n  }}\n}}"
    if kind == "nested3": return f"foreach a {{1 2}} {{\n  foreach c {{1 2}} {{\n    foreach i {{1 2 3}} {{\n{shift(b,2)}\n    }}\n  }}\n}}"
    if kind == "nested4": return f"foreach a {{1 2}} {{\n  for {{set c 0}} {{$c < 2}} {{incr c}} {{\n    set d 0\n    while {{$d < 2}} {{\n      incr d\n      foreach i {{1 2 3}} {{\n{shift(b,3)}\n      }}\n    }}\n  }}\n}}"
    if kind == "foreach2": return f"foreach {{i j}} {{1 2 3 4 5 6}} {{\n{b}\n}}"
    if kind == "lmap": return None
    raise KeyError(kind)
POST = {
 "llength": "puts [llength $ys]",
 "lindex": "puts [lindex $ys 0]",
 "foreach": "foreach e $ys {puts $e}",
 "expr": "puts [expr {[llength $ys] + 1}]",
 "join": "puts [join $ys ,]",
 "lsort": "puts [lsort $ys]",
 "lrange": "puts [lrange $ys 0 0]",
 "lsearch": "puts [lsearch $ys 3]",
 "puts": "puts $ys",
 "interp": 'puts "ys=$ys"',
}
POSTJ = {  # string ops on the accumulator after the loop: expected judgement
 "strlen": "puts [string length $ys]",
 "strmap": "puts [string map {a b} $ys]",
 "strmatch": "puts [string match *1* $ys]",
 "regexp": "puts [regexp {1} $ys]",
 "strtoupper": "puts [string toupper $ys]",
}
def wrap_proc(src, ret="$ys"):
    return "proc run {} {\n" + "\n".join("    " + l if l else l for l in src.split("\n")) + f"\n    return {ret}\n}}\nputs [run]"

# ---- A: systematic clear matrix (init x op x cond), rotating loop kind & proc/top
LOOPS = ["foreach", "while", "for", "nested2", "foreach2"]
CONDS = ["if", "ifelse", "ifelif", "switch", "catch", "catchif", "break", "continue"]
n = 0
for ik, iv in INITS.items():
    for ok in ["lappend", "linsert", "concat"]:
        for ck in CONDS:
            lk = LOOPS[n % len(LOOPS)]; n += 1
            body = cond(ck, OPS[ok])
            src = f"set ys {iv}\n" + loop(lk, body) + "\nputs [llength $ys]"
            if n % 3 == 0: src = wrap_proc(f"set ys {iv}\n" + loop(lk, body), "[llength $ys]"); kind = "proc"
            else: kind = "top"
            add("A", "clear", src, f"{ik}-{ok}-{ck}-{lk}-{kind}")
for ik in ["ne", "nelist"]:
    for ck in CONDS:
        lk = LOOPS[n % len(LOOPS)]; n += 1
        add("A", "clear", f"set ys {INITS[ik]}\n" + loop(lk, cond(ck, OPS['lset'])) + "\nputs $ys", f"{ik}-lset-{ck}-{lk}")
for ik in ["brace", "dq", "list", "ne"]:
    for ck in ["if", "ifelse", "switch", "catch", "break"]:
        lk = LOOPS[n % len(LOOPS)]; n += 1
        add("A", "clear", f"set ys {INITS[ik]}\n" + loop(lk, cond(ck, OPS['dictlappend'])) + "\nputs [dict size $ys]", f"{ik}-dictlappend-{ck}-{lk}", True)

# ---- B: loop kinds x top/proc (lappend {}) and uncond twin
for lk in ["foreach", "while", "for", "nested2", "nested3", "nested4", "foreach2"]:
    for pk in ["top", "proc"]:
        for ck in ["if", "uncond"]:
            body = cond(ck, OPS["lappend"])
            s = "set ys {}\n" + loop(lk, body)
            src = wrap_proc(s, "[llength $ys]") if pk == "proc" else s + "\nputs [llength $ys]"
            add("B", "clear", src, f"{lk}-{pk}-{ck}")

# ---- C: post-loop uses
for pk, pv in POST.items():
    for ck in ["if", "switch"]:
        add("C", "clear", "set ys {}\n" + loop("foreach", cond(ck, OPS["lappend"])) + "\n" + pv, f"{pk}-{ck}")
    add("C", "clear", wrap_proc("set ys {}\n" + loop("while", cond("if", OPS["lappend"])) + "\n" + pv, "$ys"), f"{pk}-proc-while")
for pk, pv in POSTJ.items():
    add("C", "judg", "set ys {}\n" + loop("foreach", cond("if", OPS["lappend"])) + "\n" + pv, f"{pk}-top")
    add("C", "judg", wrap_proc("set ys {}\n" + loop("foreach", cond("if", OPS["lappend"])) + "\n" + pv, "1"), f"{pk}-proc")
# uncond twin of the judg ones, for comparison
for pk, pv in POSTJ.items():
    add("C", "judg", "set ys {}\n" + loop("foreach", cond("uncond", OPS["lappend"])) + "\n" + pv, f"{pk}-uncond")

# ---- D: multiple accumulators / reassign
add("D", "clear", """
set a {}; set b {}; set c {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend a $i} elseif {$i == 2} {lappend b $i}
    if {$i > 3} {lappend c $i}
}
puts [list [llength $a] [llength $b] [llength $c]]
""", "three-accums")
add("D", "clear", """
set a {}; set b {}; set c {}; set d {}; set e {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend a $i}
    if {$i == 2} {lappend b $i}
    switch $i {3 {lappend c $i} 4 {lappend d $i} default {lappend e $i}}
}
puts [list [llength $a] [llength $b] [llength $c] [llength $d] [llength $e]]
""", "five-accums")
add("D", "clear", """
set ys {}; set zs {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i; lappend zs [list $i $i]}
}
puts [list $ys $zs]
""", "pair-same-cond")
add("D", "clear", """
set ys {}; set zs {a}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i} else {lappend zs $i}
}
puts [list $ys $zs]
""", "complementary-arms")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    set ys {}
    if {$i % 2} {lappend ys $i}
    puts [llength $ys]
}
""", "reset-in-loop")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    if {$i == 4} {set ys {}}
}
puts [llength $ys]
""", "reset-conditional")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    set ys [lrange $ys 0 2]
}
puts [llength $ys]
""", "lrange-reassign")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    set ys [lsort -integer $ys]
}
puts [llength $ys]
""", "lsort-reassign")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    set ys [lreplace $ys 0 -1 x]
}
puts [llength $ys]
""", "lreplace-reassign")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    set ys [split [join $ys ,] ,]
}
puts [llength $ys]
""", "split-join-reassign")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i == 3} {set ys [list x y]}
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
""", "list-reassign-cond")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i == 3} {set ys {p q}}
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
""", "braced-reassign-cond")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i == 3} {set ys ""}
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
""", "dq-reassign-cond")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    lappend ys z
}
puts [llength $ys]
""", "cond-then-uncond")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    lappend ys z
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
""", "uncond-then-cond")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    puts [llength $ys]
    puts [lindex $ys end]
}
""", "list-use-in-loop")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    foreach e $ys {puts $e}
}
""", "foreach-over-acc-in-loop")
add("D", "clear", """
set ys {}
set n 0
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i; incr n}
}
puts [expr {$n + [llength $ys]}]
""", "counter-alongside")
add("D", "clear", """
set ys {}
set total 0
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    set total [expr {$total + $i}]
}
puts [list $ys $total]
""", "int-alongside")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys [expr {$i * 2}]}
}
puts [lindex $ys 0]
""", "expr-elements")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
set zs $ys
lappend zs 9
puts [list $ys $zs]
""", "copy-after-loop")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
""", "two-sequential-loops")
add("D", "clear", """
set ys {}
foreach i {1 2 3} {
    foreach j {1 2 3} {
        if {$i == $j} {lappend ys [list $i $j]}
    }
}
puts [llength $ys]
""", "nested-pairs")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i} else {lappend ys [list $i]}
}
puts [llength $ys]
""", "both-arms-lappend")
add("D", "clear", """
set ys {}
set i 0
while {1} {
    incr i
    if {$i > 5} break
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
""", "while1-break")
add("D", "clear", """
set ys {}
set i 0
while {$i < 5} {
    incr i
    if {$i == 2} continue
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
""", "while-continue")
add("D", "clear", """
proc collect {items} {
    set out {}
    foreach it $items {
        if {$it > 2} {lappend out $it}
    }
    return $out
}
puts [collect {1 2 3 4}]
""", "proc-return-acc")
add("D", "clear", """
proc collect {items} {
    set out {}
    foreach it $items {
        if {$it > 2} {lappend out $it}
    }
    return [llength $out]
}
puts [collect {1 2 3 4}]
""", "proc-return-llength")
add("D", "clear", """
proc collect {items} {
    set out {}
    foreach it $items {
        if {$it > 2} {lappend out $it}
    }
    return [lindex $out 0]
}
puts [collect {1 2 3 4}]
""", "proc-return-lindex")
add("D", "clear", """
proc collect {items} {
    set out {}
    foreach it $items {
        if {$it > 2} {lappend out $it}
    }
    set out
}
puts [collect {1 2 3 4}]
""", "proc-implicit-return")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
puts [expr {[llength $ys] > 2 ? "many" : "few"}]
""", "post-expr-ternary")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
if {[llength $ys]} {puts nonempty}
while {[llength $ys]} {set ys [lrange $ys 1 end]}
""", "post-while-llength")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
lassign $ys a b
puts [list $a $b]
""", "post-lassign")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
puts [llength [lsort $ys]]
set ys [lsort -unique $ys]
puts [llength $ys]
""", "post-lsort-reassign")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
array set arr [list n [llength $ys]]
puts $arr(n)
""", "post-array")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
set d [dict create items $ys]
puts [dict get $d items]
""", "post-dict-create", True)
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
puts [lindex $ys 0]
puts [lindex $ys 1]
puts [lindex $ys end]
""", "post-multi-lindex")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
puts [lsearch -exact $ys 3]
puts [llength [concat $ys $ys]]
""", "post-lsearch-concat")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
lappend ys 9
lappend ys 10
puts [llength $ys]
""", "post-lappend")
add("D", "clear", """
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
set ys [linsert $ys 0 first]
puts [lindex $ys 0]
""", "post-linsert")

# ---- E: genuine shimmers (expect warn)
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    lappend ys $i
    puts [string length $ys]
}
""", "strlen-in-loop-uncond")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    puts [string length $ys]
}
""", "strlen-in-loop-cond")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    puts [string toupper $ys]
}
""", "strupper-in-loop-cond")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    puts [string range $ys 0 1]
}
""", "strrange-in-loop-cond")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    append ys "x"
}
""", "append-in-loop-cond")
add("E", "warn", """
set ys [list a b]
foreach i {1 2 3} {
    append ys "x"
    lappend ys $i
}
""", "append-then-lappend")
add("E", "warn", """
set ys [list a b]
append ys "x"
puts [llength $ys]
""", "append-to-list-top")
add("E", "warn", """
set ys {}
lappend ys 1 2 3
puts [string length $ys]
""", "strlen-after-lappend-top")
add("E", "warn", """
set ys [list 1 2 3]
puts [string length $ys]
puts [llength $ys]
""", "strlen-then-llength-top")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i} else {set ys "s$i"}
}
puts $ys
""", "list-or-string-arms")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    set ys "$ys,"
}
puts $ys
""", "list-then-string-interp")
add("E", "warn", """
proc g {items} {
    set acc {}
    foreach x $items {
        if {$x > 1} {lappend acc $x}
        set acc "$acc,"
    }
    return $acc
}
puts [g {1 2 3}]
""", "g-cond-proc")
add("E", "warn", """
set x abc
set x [list $x]
puts [string length $x]
puts [llength $x]
""", "string-then-list")
add("E", "warn", """
set x "a b c"
puts [string length $x]
puts [llength $x]
puts [string length $x]
puts [llength $x]
""", "string-list-alternate-top")
add("E", "warn", """
set x 0
foreach i {1 2 3} {
    incr x
    if {$i == 3} {set x [list a b]}
}
puts [llength $x]
""", "int-list-loop-exit")
add("E", "warn", """
set x 0
foreach i {1 2 3} {
    incr x
    puts [lindex $x 0]
}
""", "lindex-on-int-in-loop")
add("E", "warn", """
set n [expr {[llength $argv] * 7}]
puts [lindex $n 0]
""", "int-to-lindex-top")
add("E", "warn", """
proc p {c} {
    set x 1
    foreach i {1 2 3} {
        if {$c} {set x [list a b]}
    }
    puts [llength $x]
}
p 1
""", "int-list-proc")
add("E", "warn", """
proc p {c n} {
    set x {}
    foreach i {1 2 3} {
        if {$c} {lappend x $i} else {set x "s$n"}
    }
    puts $x
}
p 1 2
""", "list-string-arms-proc")
add("E", "warn", """
set ys {}
set n [llength $argv]
foreach i {1 2 3} {
    if {$n == 0} {lappend ys $i} else {set ys "s$n"}
}
puts $ys
""", "j-like")
add("E", "warn", """
set total 0
foreach item {1 2 3} {
    set total [expr {$total + 1}]
    set total [string range $total 0 end]
}
puts $total
""", "kcs-s102")
add("E", "warn", """
set total 0
foreach item {1 2 3} {
    if {$item % 2} {
        set total [expr {$total + 1}]
        set total [string range $total 0 end]
    }
}
puts $total
""", "kcs-s102-cond")
add("E", "warn", """
set items [list 1 2 3]
foreach item $items {
    puts [expr {$item + 0}]
    puts [lindex $item 0]
}
""", "kcs-s101")
add("E", "warn", """
set v 5
expr {$v + 1}
lindex $v 0
""", "kcs-s100")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    set n [expr {$i * 2}]
    set ys $n
}
puts $ys
""", "int-reassign-in-loop")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    if {$i == 2} {set ys [expr {$i * 2}]}
}
puts [llength $ys]
""", "int-or-list-join")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    if {$i == 2} {set ys "word"}
}
puts [llength $ys]
""", "str-literal-cond-join")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i} else {append ys $i}
}
puts [llength $ys]
""", "append-arm")
add("E", "warn", """
set ys {}
set s ""
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    append s $i
}
puts [string length $s]
puts [string length $ys]
""", "strlen-after-loop-with-append-sibling")
add("E", "warn", """
set ys {}
for {set k 0} {$k < 3} {incr k} {
    if {$k % 2} {lappend ys $k}
    set ys [string trim $ys]
}
puts $ys
""", "for-strtrim-reassign")
add("E", "warn", """
set ys {}
set k 0
while {$k < 3} {
    incr k
    if {$k % 2} {lappend ys $k}
    set ys [string map {1 one} $ys]
}
puts $ys
""", "while-strmap-reassign")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    foreach j {1 2} {
        if {$j == 1} {lappend ys $i}
        set ys [string toupper $ys]
    }
}
puts $ys
""", "nested-strupper-reassign")
add("E", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    set cnt [expr {[llength $ys] + 0}]
    set ys $cnt
    lappend ys 1
}
""", "list-int-list-cycle")
add("E", "warn", """
set a 5
set b [list $a]
puts [expr {$a + 1}]
puts [lindex $a 0]
puts [expr {$a + 1}]
puts [lindex $a 0]
""", "alternate-int-list-top")
add("E", "warn", """
set x 0
for {set k 0} {$k < 3} {incr k} {
    incr x
    if {$k == 2} {set x [list 1 2]}
}
puts [llength $x]
""", "for-int-list")
add("E", "warn", """
set x 0
set k 0
while {$k < 3} {
    incr k
    incr x
    if {$k == 3} {set x [list 1 2]}
}
puts [llength $x]
""", "while-int-list")
add("E", "warn", """
set x 0
foreach a {1 2} {
    foreach i {1 2 3} {
        incr x
        if {$a == 2 && $i == 3} {set x [list 1 2]}
    }
}
puts [llength $x]
""", "nested-int-list")
add("E", "warn", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i}
    if {$i == 2} {set ys "a b"; set n [llength $ys]}
}
""", "str-then-llength-in-loop")

# ---- F: phi-resolution corner cases
add("F", "clear", """
set ys {}
foreach i {} {
    lappend ys $i
}
puts [llength $ys]
""", "empty-foreach-body-never")
add("F", "clear", """
set ys {}
set empty {}
foreach i $empty {
    if {$i} {lappend ys $i}
}
puts [llength $ys]
""", "foreach-over-empty-var")
add("F", "clear", """
set ys {}
while {0} {
    lappend ys 1
}
puts [llength $ys]
""", "while0")
add("F", "clear", """
set ys {}
foreach i {1 2 3} {
}
puts [llength $ys]
""", "empty-body")
add("F", "clear", """
set ys {}
foreach i {1 2 3} {
    if {$i == 2} {
    }
}
puts [llength $ys]
""", "empty-if-body")
add("F", "clear", """
set ys {}
foreach i {1 2 3} {
    if {$i == 2} {
    } else {
        lappend ys $i
    }
}
puts [llength $ys]
""", "empty-then-arm")
add("F", "clear", """
set ys {}
foreach i {1 2 3} {
    if {$i == 2} {
        lappend ys $i
    } else {
    }
}
puts [llength $ys]
""", "empty-else-arm")
add("F", "clear", """
set ys {}
foreach i {1 2 3} {
    if {$i == 2} {continue}
    if {$i == 3} {break}
    lappend ys $i
}
puts [llength $ys]
""", "break-continue-only")
add("F", "clear", """
if {[llength $argv] >= 0} {
    set ys {}
}
foreach i {1 2 3} {
    lappend ys $i
}
puts [llength $ys]
""", "defined-one-arm-uncond-loop")
add("F", "clear", """
if {[llength $argv] < 0} {
    set ys {}
}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
puts [info exists ys]
""", "defined-one-arm-never")
add("F", "clear", """
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
puts [info exists ys]
""", "undefined-init-lappend")
add("F", "clear", """
foreach i {1 2 3} {
    if {$i == 1} {set ys {}}
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
""", "defined-in-loop-one-arm")
add("F", "clear", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    if {$i == 3} {unset ys}
}
puts [info exists ys]
""", "unset-in-loop-last")
add("F", "clear", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    if {$i == 2} {unset ys}
}
puts [info exists ys]
""", "unset-in-loop-middle")
add("F", "clear", """
set ys {}
foreach i {1 2 3} {
    if {[info exists ys]} {lappend ys $i} else {set ys {}}
    unset ys
}
""", "unset-every-iteration")
add("F", "clear", """
set ys {}
foreach i {1 2 3} {
    unset -nocomplain ys
    if {$i % 2} {lappend ys $i}
}
puts [info exists ys]
""", "unset-nocomplain-then-lappend")
add("F", "clear", """
set ys {}
proc f {} {
    global ys
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
    }
}
f
puts [llength $ys]
""", "global-acc")
add("F", "clear", """
proc f {} {
    global ys
    set ys {}
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
    }
    puts [llength $ys]
}
f
""", "global-init-in-proc")
add("F", "clear", """
proc f {var} {
    upvar 1 $var ys
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
    }
}
set acc {}
f acc
puts [llength $acc]
""", "upvar-acc")
add("F", "clear", """
proc f {} {
    upvar 0 local ys
    set ys {}
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
    }
    puts [llength $ys]
}
f
""", "upvar0-acc")
add("F", "clear", """
namespace eval ns {
    variable ys {}
    proc add {} {
        variable ys
        foreach i {1 2 3} {
            if {$i % 2} {lappend ys $i}
        }
    }
}
ns::add
puts [llength $ns::ys]
""", "namespace-variable-acc")
add("F", "clear", """
proc cnt {l} {return [llength $l]}
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i}
}
puts [cnt $ys]
""", "pass-to-proc-after")
add("F", "clear", """
proc cnt {l} {return [llength $l]}
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i}
    puts [cnt $ys]
}
""", "pass-to-proc-in-loop")
add("F", "clear", """
proc add {lv v} {
    upvar 1 $lv l
    lappend l $v
}
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {add ys $i}
}
puts [llength $ys]
""", "append-via-upvar-proc")
add("F", "clear", """
proc app {l v} {return [concat $l [list $v]]}
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {set ys [app $ys $i]}
}
puts [llength $ys]
""", "append-via-pure-proc")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {eval lappend ys $i}
}
puts [llength $ys]
""", "eval-lappend")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {uplevel 0 [list lappend ys $i]}
}
puts [llength $ys]
""", "uplevel-lappend")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {set cmd lappend; $cmd ys $i}
}
puts [llength $ys]
""", "dynamic-cmd-lappend")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys {*}{a b}}
}
puts [llength $ys]
""", "expand-lappend-skip84")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys}
}
puts [llength $ys]
""", "lappend-no-values")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i $i $i}
}
puts [llength $ys]
""", "lappend-many")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys [list $i]} else {lappend ys {}}
}
puts [llength $ys]
""", "lappend-empty-elem")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys {}}
}
puts [llength $ys]
""", "lappend-only-empty")
add("F", "clear", """
set ys {}
set ys2 {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i} else {lappend ys2 $i}
    if {$i == 3} {set tmp $ys; set ys $ys2; set ys2 $tmp}
}
puts [list $ys $ys2]
""", "swap-accumulators")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    set ys2 $ys
    if {$i % 2} {lappend ys2 $i}
    set ys $ys2
}
puts [llength $ys]
""", "alias-copy-roundtrip")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i}
    set last [lindex $ys end]
}
puts $last
""", "lindex-end-in-loop")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i}
    if {[llength $ys] > 1} {break}
}
puts [llength $ys]
""", "llength-break-in-loop")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {[lsearch $ys $i] < 0} {lappend ys $i}
}
puts [llength $ys]
""", "lsearch-guard-unique")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$i ni $ys} {lappend ys $i}
}
puts [llength $ys]
""", "ni-guard-skip84")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {[llength $ys] < 2} {lappend ys $i}
}
puts [llength $ys]
""", "llength-guard")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {[lindex $ys 0] ne $i} {lappend ys $i}
}
puts [llength $ys]
""", "lindex-guard")
add("F", "clear", """
set ys {}
foreach i {1 2 3 4} {
    if {$ys eq {} || [lindex $ys end] < $i} {lappend ys $i}
}
puts [llength $ys]
""", "eq-empty-guard")
add("F", "judg", """
set ys {}
foreach i {1 2 3 4} {
    if {$ys eq {}} {lappend ys $i}
}
puts [llength $ys]
""", "eq-empty-guard-simple")
add("F", "clear", """
proc deep {} {
    set out {}
    foreach a {1 2} {
        foreach b {1 2} {
            foreach c {1 2} {
                foreach d {1 2} {
                    if {$a == $b && $c != $d} {lappend out [list $a $b $c $d]}
                }
            }
        }
    }
    return [llength $out]
}
puts [deep]
""", "deep-4-foreach-proc")
add("F", "clear", """
set out {}
foreach a {1 2} {
    foreach b {1 2} {
        foreach c {1 2} {
            foreach d {1 2} {
                foreach e {1 2} {
                    if {($a + $b + $c + $d + $e) % 2} {lappend out $e}
                }
            }
        }
    }
}
puts [llength $out]
""", "deep-5-foreach")
add("F", "clear", """
set out {}
foreach a {1 2} {
    set mid {}
    foreach b {1 2} {
        set inner {}
        foreach c {1 2} {
            if {$c == 1} {lappend inner $c}
        }
        if {$b == 1} {lappend mid $inner}
    }
    if {$a == 1} {lappend out $mid}
}
puts [llength $out]
""", "three-level-each-own-acc")
add("F", "clear", """
set out {}
foreach a {1 2} {
    foreach b {1 2} {
        foreach c {1 2} {
            if {$c == 1} {lappend out $c}
        }
        if {$b == 1} {lappend out $b}
    }
    if {$a == 1} {lappend out $a}
}
puts [llength $out]
""", "three-level-shared-acc")
# long chains
def chain(n, op):
    s = "set ys {}\nset i 3\n"
    for k in range(n): s += f"if {{$i == {k}}} {{lappend ys {k}}}\n"
    return s + "puts [llength $ys]"
add("F", "clear", chain(50, 0), "chain-50-seq-if-noloop")
add("F", "clear", chain(200, 0), "chain-200-seq-if-noloop")
def chainloop(n):
    s = "set ys {}\nforeach i {1 2 3} {\n"
    for k in range(n): s += f"    if {{$i == {k}}} {{lappend ys {k}}}\n"
    return s + "}\nputs [llength $ys]"
add("F", "clear", chainloop(30), "chain-30-if-in-loop")
add("F", "clear", chainloop(100), "chain-100-if-in-loop")
add("F", "clear", chainloop(300), "chain-300-if-in-loop")
def chainelif(n):
    s = "set ys {}\nforeach i {1 2 3} {\n    if {$i == -1} {lappend ys x}"
    for k in range(n): s += f" elseif {{$i == {k}}} {{lappend ys {k}}}"
    return s + "\n}\nputs [llength $ys]"
add("F", "clear", chainelif(100), "chain-100-elseif")
def manyacc(n):
    s = "".join(f"set a{k} {{}}\n" for k in range(n))
    s += "foreach i {1 2 3} {\n"
    for k in range(n): s += f"    if {{$i == {k % 4}}} {{lappend a{k} $i}}\n"
    s += "}\nputs [llength $a0]"
    return s
add("F", "clear", manyacc(20), "accs-20")
add("F", "clear", manyacc(60), "accs-60")
add("F", "clear", manyacc(150), "accs-150")
def chainphi(n):
    s = "set ys {}\nforeach i {1 2 3} {\n"
    for k in range(n): s += f"    if {{$i == {k}}} {{lappend ys {k}}} else {{set ys [linsert $ys 0 {k}]}}\n"
    return s + "}\nputs [llength $ys]"
add("F", "clear", chainphi(40), "chain-40-ifelse-phi")
def deepnest(n):
    s = "set ys {}\n"
    for k in range(n): s += "    " * k + f"foreach i{k} {{1 2}} {{\n"
    s += "    " * n + f"if {{$i{n-1} == 1}} {{lappend ys $i{n-1}}}\n"
    for k in reversed(range(n)): s += "    " * k + "}\n"
    return s + "puts [llength $ys]"
add("F", "clear", deepnest(6), "nest-6")
add("F", "clear", deepnest(8), "nest-8")
add("F", "clear", deepnest(10), "nest-10")
def deepif(n):
    s = "set ys {}\nforeach i {1 2 3} {\n"
    for k in range(n): s += "    " * (k+1) + f"if {{$i > {k % 2}}} {{\n"
    s += "    " * (n+1) + "lappend ys $i\n"
    for k in reversed(range(n)): s += "    " * (k+1) + "}\n"
    return s + "}\nputs [llength $ys]"
add("F", "clear", deepif(25), "deepif-25")
# genuine shimmer deep in a chain: still warn
add("F", "warn", chainloop(30).replace("puts [llength $ys]", "puts [string length $ys]").replace("lappend ys 29}", "lappend ys 29; append ys x}"), "chain-30-with-append")
add("F", "warn", """
set ys {}
foreach i {1 2 3} {
    foreach j {1 2 3} {
        foreach k {1 2} {
            if {$k == 1} {lappend ys $k} else {append ys x}
        }
    }
}
puts [llength $ys]
""", "deep-3-append-arm")
add("F", "warn", """
set ys {}
foreach i {1 2 3} {
    foreach j {1 2 3} {
        foreach k {1 2} {
            if {$k == 1} {lappend ys $k}
        }
        set ys "$ys!"
    }
}
puts [llength $ys]
""", "deep-3-string-mid-level")
add("F", "warn", """
set ys {}
foreach i {1 2 3} {
    foreach j {1 2 3} {
        if {$j == 1} {lappend ys $j}
        foreach k {1 2} {
            puts [string length $ys]
        }
    }
}
""", "deep-3-strlen-inner")
add("F", "warn", """
proc f {} {
    global ys
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i} else {append ys x}
    }
}
set ys {}
f
""", "global-append-arm")
add("F", "warn", """
proc f {var} {
    upvar 1 $var ys
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
        set ys "$ys;"
    }
}
set acc {}
f acc
""", "upvar-string-reassign")
# fix-only-affects-empty: non-empty init, genuine string
add("F", "warn", """
set ys {a b}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i} else {set ys "str$i"}
}
puts $ys
""", "nonempty-init-string-arm")
add("F", "warn", """
set ys [list a b]
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i} else {set ys "str$i"}
}
puts $ys
""", "list-init-string-arm")
add("F", "warn", """
set ys ""
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i} else {set ys "str$i"}
}
puts $ys
""", "dq-init-string-arm")
add("F", "warn", """
set ys [list]
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i} else {set ys "str$i"}
}
puts $ys
""", "listcmd-init-string-arm")
add("F", "warn", """
set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i} else {set ys [expr {$i + 1}]}
}
puts $ys
""", "int-arm")
add("F", "warn", """
set ys {}
foreach i {1 2 3} {
    switch $i {
        1 {lappend ys $i}
        2 {set ys "two"}
        default {}
    }
}
puts $ys
""", "switch-string-arm")
add("F", "warn", """
set ys {}
foreach i {1 2 3} {
    catch {lappend ys $i}
    catch {set ys "x$i"}
}
puts $ys
""", "catch-string-arm")

# ---- G: literal-initialiser family and unconditional / dict twins
for iname, iv in [("brace", "{}"), ("dq", '""'), ("list", "[list]"), ("ne2", "{a b}"), ("ne1", "{x}"), ("num", "{0}"), ("word", "abc"), ("dqne", '"a b"'), ("nelist", "[list a b]"), ("lrange", "[lrange {a b} 0 -1]"), ("split", '[split ""]'), ("lsortc", "[lsort {}]"), ("copyvar", "$e0")]:
    pre = "set e0 {}\n" if iname == "copyvar" else ""
    add("G", "clear", pre + f"set ys {iv}\nforeach i {{1 2 3}} {{\n    lappend ys $i\n}}\nputs [llength $ys]", f"{iname}-uncond-foreach")
    add("G", "clear", pre + f"set ys {iv}\nforeach i {{1 2 3}} {{\n    if {{$i % 2}} {{lappend ys $i}}\n}}\nputs [llength $ys]", f"{iname}-cond-foreach")
    add("G", "clear", pre + f"set ys {iv}\nforeach i {{1 2 3}} {{\n    if {{$i % 2}} {{lappend ys $i}}\n}}\nputs [lindex $ys 0]", f"{iname}-cond-foreach-lindex")
    add("G", "clear", "proc p {} {\n" + pre + f"    set ys {iv}\n    foreach i {{1 2 3}} {{\n        if {{$i % 2}} {{lappend ys $i}}\n    }}\n    return [llength $ys]\n}}\nputs [p]", f"{iname}-cond-proc")
for iname, iv in [("brace", "{}"), ("dq", '""'), ("list", "[list]"), ("ne2", "{a b}")]:
    add("G", "clear", f"set ys {iv}\nforeach i {{1 2 3}} {{\n    dict lappend ys k $i\n}}\nputs [dict size $ys]", f"dict-{iname}-uncond", True)
    add("G", "clear", f"set ys {iv}\nforeach i {{1 2 3}} {{\n    dict set ys k$i $i\n}}\nputs [dict size $ys]", f"dictset-{iname}-uncond", True)
    add("G", "clear", f"set ys {iv}\nforeach i {{1 2 3}} {{\n    if {{$i % 2}} {{dict set ys k$i $i}}\n}}\nputs [dict size $ys]", f"dictset-{iname}-cond", True)
    add("G", "clear", f"set ys {iv}\nforeach i {{1 2 3}} {{\n    dict incr ys k\n}}\nputs [dict size $ys]", f"dictincr-{iname}-uncond", True)
add("G", "clear", "set ys {a b}\nlappend ys c\nlappend ys d\nputs [llength $ys]", "ne2-straightline")
add("G", "clear", "set ys {a b}\nif {[llength $argv]} {lappend ys c}\nputs [llength $ys]", "ne2-cond-noloop")
add("G", "clear", "set q {1 2 3}\nset n 0\nwhile {[llength $q]} {\n    set q [lrange $q 1 end]\n    if {[llength $q] == 1 && [incr n] < 3} {lappend q 9}\n}\nputs ok", "worklist-queue-ne")
add("G", "clear", "set stack {}\nlappend stack 1\nwhile {[llength $stack]} {\n    set top [lindex $stack end]\n    set stack [lrange $stack 0 end-1]\n    if {$top < 3} {lappend stack [expr {$top + 1}]}\n}\nputs ok", "worklist-stack-empty")
add("G", "clear", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nputs [llength $ys]", "three-sequential-loops")
add("G", "clear", "set ys {}\nforeach i {1 2 3} {\n    lappend ys $i\n}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nputs [llength $ys]", "uncond-then-cond-loop")
add("G", "clear", "set ys [list 1]\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nputs [llength $ys]", "listcmd-two-seq-cond-loops")
add("G", "clear", "proc p {ys} {\n    foreach i {1 2 3} {\n        if {$i % 2} {lappend ys $i}\n    }\n    return $ys\n}\nputs [p {}]\nputs [p {a b}]", "param-accumulator")

# ---- H: misc phi / binding corner cases
add("H", "clear", "set ys {}\nupvar 0 ys alias\nforeach i {1 2 3} {\n    if {$i % 2} {lappend alias $i}\n}\nputs [llength $ys]", "upvar0-alias-in-loop")
add("H", "clear", "proc f {} {\n    set ys {}\n    foreach i {1 2 3} {\n        if {$i % 2} {lappend ys $i; return $ys}\n    }\n    return $ys\n}\nputs [f]", "return-in-loop")
add("H", "clear", "proc f {} {\n    set ys {}\n    while 1 {\n        if {[llength $ys] > 2} break\n        lappend ys x\n    }\n    return $ys\n}\nputs [f]", "while1-break-uncond")
add("H", "clear", "proc f {} {\n    set ys {}\n    set i 0\n    while 1 {\n        incr i\n        if {$i > 5} break\n        if {$i % 2} {lappend ys $i}\n    }\n    return $ys\n}\nputs [f]", "while1-break-cond")
add("H", "clear", "if {[llength $argv]} {\n    set ys {}\n} else {\n    set ys [list x]\n}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nputs [llength $ys]", "init-two-arms-then-loop")
add("H", "clear", "set e {}\nset ys $e\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nputs [llength $ys]", "init-from-var")
add("H", "clear", "set a(x) {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend a(x) $i}\n}\nputs [llength $a(x)]", "array-elem-acc")
add("H", "clear", "array set a {x {}}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend a(x) $i}\n}\nputs [llength $a(x)]", "array-set-acc")
add("H", "clear", "set s {}\nforeach i {1 2 3} {\n    if {$i % 2} {append s $i}\n}\nputs [string length $s]", "string-accumulator-append")
add("H", "clear", "set s {}\nforeach i {1 2 3} {\n    if {$i % 2} {set s \"$s$i,\"}\n}\nputs [string length $s]", "string-accumulator-interp")
add("H", "clear", "set s {}\nforeach i {1 2 3} {\n    if {$i % 2} {set s [string cat $s $i]}\n}\nputs [string length $s]", "string-accumulator-cat-skip84")
add("H", "judg", "set n {}\nforeach i {1 2 3} {\n    if {$i == 2} {set n [expr {$i + 1}]}\n}\nputs [string length $n]", "empty-or-int-strlen")
add("H", "judg", "set n {}\nforeach i {1 2 3} {\n    if {$i == 2} {set n [expr {$i + 1}]}\n}\nif {$n ne {}} {puts [expr {$n + 1}]}", "empty-or-int-expr")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nset ys \"after\"\nputs [string length $ys]", "post-loop-string-reassign")
add("H", "judg", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nset ys \"after\"\nputs [lindex $ys 0]", "post-loop-string-then-list")
add("H", "judg", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nset ys [string trim $ys]\nputs [lindex $ys 0]", "post-loop-strtrim-then-list")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nset n [llength $ys]\nputs [expr {$n + 1}]", "post-llength-expr")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nputs [expr {[llength $ys] + [llength $ys]}]", "post-expr-two-llength")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nputs [lindex $ys 0]\nputs [llength $ys]\nputs [lindex $ys 0]", "post-alternating-list-ops")
add("H", "clear", "set ys {}\nset zs {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i} else {lappend zs $i}\n}\nputs [llength [concat $ys $zs]]", "both-accs-concat")
add("H", "clear", "proc f {} {\n    set ys {}\n    foreach i {1 2 3} {\n        foreach j {1 2} {\n            if {$i == $j} {lappend ys $i; break}\n        }\n    }\n    return [llength $ys]\n}\nputs [f]", "inner-break-nested")
add("H", "clear", "proc f {} {\n    set ys {}\n    foreach i {1 2 3} {\n        foreach j {1 2} {\n            if {$i == $j} {continue}\n            lappend ys $i\n        }\n    }\n    return [llength $ys]\n}\nputs [f]", "inner-continue-nested")
add("H", "clear", "proc f {} {\n    set ys {}\n    foreach i {1 2 3} {\n        try {\n            if {$i == 2} {error x}\n            lappend ys $i\n        } on error {} {\n            lappend ys err\n        }\n    }\n    return [llength $ys]\n}\nputs [f]", "try-skip84-85")
add("H", "clear", "proc f {} {\n    set ys {}\n    foreach i {1 2 3} {\n        if {[catch {expr {1 / ($i - 2)}} r]} {lappend ys err} else {lappend ys $r}\n    }\n    return [llength $ys]\n}\nputs [f]", "catch-both-arms")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    set ys [lreplace $ys end end]\n    if {$i % 2} {lappend ys $i}\n}\nputs [llength $ys]", "lreplace-on-empty-start")
add("H", "clear", "set ys {}\nforeach {a b} {1 2 3 4} {\n    if {$a < 3} {lappend ys [list $a $b]}\n}\nputs [llength $ys]", "foreach-pairs")
add("H", "clear", "set ys {}\nforeach a {1 2 3} b {4 5 6} {\n    if {$a < 3} {lappend ys [list $a $b]}\n}\nputs [llength $ys]", "foreach-parallel")
add("H", "clear", "set ys {}\nset d [dict create a 1 b 2]\ndict for {k v} $d {\n    if {$v > 1} {lappend ys $k}\n}\nputs [llength $ys]", "dict-for-skip84")
add("H", "clear", "set ys {}\nfor {set i 0} {$i < 5} {incr i} {\n    for {set j 0} {$j < 5} {incr j} {\n        if {$i == $j} {lappend ys $i}\n    }\n}\nputs [llength $ys]", "for-for-diag")
add("H", "clear", "set ys {}\nset i 0\nwhile {$i < 5} {\n    set j 0\n    while {$j < 5} {\n        if {$i == $j} {lappend ys $i}\n        incr j\n    }\n    incr i\n}\nputs [llength $ys]", "while-while-diag")
add("H", "clear", "set ys {}\nset n 0\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i; incr n}\n}\nputs \"$n [llength $ys]\"", "counter-and-list-interp")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    switch -- $i {\n        1 {lappend ys one}\n        2 {lappend ys two}\n        default {lappend ys other}\n    }\n}\nputs [llength $ys]", "switch-all-arms-append")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    switch -- $i {\n        1 {lappend ys one}\n        2 {}\n        default {}\n    }\n}\nputs [llength $ys]", "switch-empty-arms")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    switch -regexp -- $i {\n        {^[12]$} {lappend ys $i}\n        default {}\n    }\n}\nputs [llength $ys]", "switch-regexp")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2} {\n        lappend ys $i\n    } elseif {$i == 2} {\n        lappend ys two\n    } else {\n        lappend ys other\n    }\n}\nputs [llength $ys]", "elseif-all-append")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    expr {$i % 2 ? [lappend ys $i] : 0}\n}\nputs [llength $ys]", "ternary-lappend")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2 && [lappend ys $i] ne {}} {}\n}\nputs [llength $ys]", "lappend-in-condition")
add("H", "clear", "proc f {} {\n    set ys {}\n    foreach i {1 2 3} {\n        if {$i % 2} {lappend ys $i}\n    }\n    set ys\n}\nproc g {} {\n    foreach x [f] {puts $x}\n}\ng", "return-feeds-foreach")
add("H", "clear", "proc f {} {\n    set ys {}\n    foreach i {1 2 3} {\n        if {$i % 2} {lappend ys $i}\n    }\n    return -level 0 $ys\n}\nputs [llength [f]]", "return-level0")
add("H", "clear", "namespace eval n {\n    proc f {} {\n        set ys {}\n        foreach i {1 2 3} {\n            if {$i % 2} {lappend ys $i}\n        }\n        return $ys\n    }\n}\nputs [n::f]", "ns-proc")
add("H", "clear", "oo::class create C {\n    method m {} {\n        set ys {}\n        foreach i {1 2 3} {\n            if {$i % 2} {lappend ys $i}\n        }\n        return $ys\n    }\n}\nputs [[C new] m]", "oo-method-skip84-85")
add("H", "clear", "set ys {}\napply {{} {\n    upvar 1 ys acc\n    foreach i {1 2 3} {\n        if {$i % 2} {lappend acc $i}\n    }\n}}\nputs [llength $ys]", "apply-upvar-skip84")
add("H", "clear", "set ys {}\ntrace add variable ys write {apply {args {}}}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nputs [llength $ys]", "traced-var-skip84")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nputs [info exists ys]\nunset ys\nputs [info exists ys]", "post-unset")
add("H", "clear", "set ys {}\nforeach i {1 2 3} {\n    if {$i % 2} {lappend ys $i}\n}\nset zs [lsort $ys]\nset ws [lreverse $zs]\nputs $ws", "post-lsort-lreverse-skip84")
# ---- X: robustness (must not crash / hang; tclsh may error)
add("X", "judg", "", "empty-file")
add("X", "judg", "# only a comment\n", "comment-only")
add("X", "judg", "set ys {}\nforeach i {1 2} {\n    if {$i} {lappend ys $i\n", "unbalanced-brace-eof")
add("X", "judg", "set ys {}\nforeach i {1 2} {\n    if {$i} {lappend ys $i}\n", "unbalanced-loop-eof")
add("X", "judg", "set ys {}\nforeach {\n", "unbalanced-foreach-header")
add("X", "judg", "set ys {}\nforeach i {1 2} {lappend ys $i}}\nputs $ys", "extra-close-brace")
add("X", "judg", "foreach i {1 2} {if {$i} {lappend ys $i}}\nputs [llength $ys]", "oneliner-undefined")
add("X", "judg", "set ys {}; foreach i {1 2} {if {$i} {lappend ys $i}}; puts [llength $ys]", "oneliner")
add("X", "judg", "set ys {}\nforeach i {1 2} {\n    if {$i} {lappend ys $i} else {unset ys; set ys {}}\n}\nputs [llength $ys]", "unset-set-in-arm")
add("X", "judg", "proc r {n} {\n    set ys {}\n    if {$n > 0} {\n        foreach i {1 2} {\n            if {$i} {lappend ys [r [expr {$n - 1}]]}\n        }\n    }\n    return $ys\n}\nputs [r 2]", "recursive-accumulator")
add("X", "judg", "set ys {}\nforeach i {1 2} {\n    foreach j {1 2} {\n        foreach k {1 2} {\n            foreach l {1 2} {\n                foreach m {1 2} {\n                    foreach n {1 2} {\n                        foreach o {1 2} {\n                            foreach p {1 2} {\n                                if {$i == $p} {lappend ys $i}\n                            }\n                        }\n                    }\n                }\n            }\n        }\n    }\n}\nputs [llength $ys]", "nest-8-explicit")
add("X", "judg", manyacc(400), "accs-400")
add("X", "judg", deepnest(14), "nest-14")
add("X", "judg", chainphi(150), "chain-150-ifelse-phi")
add("X", "judg", deepif(80), "deepif-80")

os.makedirs(OUT, exist_ok=True)
man = []
seen = set()
for fid, cat, expect, src, d in fx:
    assert fid not in seen; seen.add(fid)
    open(os.path.join(OUT, fid + ".tcl"), "w").write(src)
    man.append({"id": fid, "cat": cat, "expect": expect, "needs85": d or "skip84" in fid or "dict" in src.split("\n")[0:0].__str__()})
json.dump(man, open(os.path.join(OUT, "manifest.json"), "w"), indent=1)
print(len(man))
