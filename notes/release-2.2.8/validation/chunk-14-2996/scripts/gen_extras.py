#!/usr/bin/env python3
"""Append extra fixtures (fx_0751+): namespace-shape persistence (#3134 area), 8.4 low-byte names, dynamic reads."""
import os, sys, re, glob
OUT = sys.argv[1]
HDR = "namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}\n"
start = 751
ex = []
def add(tag, body):
    ex.append((tag, body))
def pf(tag, setl, read_in_proc, outer, uncaught=False):
    # proc stores, optional in-proc read, outer top-level read afterwards
    add(tag, HDR + f"proc PN {{}} {{{setl}; {read_in_proc}}}\nPN\nif {{[catch {{{outer}}} r]}} {{puts \"ERR: $r\"}} else {{puts \"OK: $r\"}}\n")
# E-outer: proc-stored namespace-qualified variables read after return
shapes = [("a::b", "$a::b"), ("a:::b", "$a:::b"), ("::a::b", "$::a::b"), ("a::b::c", "$a::b::c"),
          ("::g", "$::g"), ("::::a::b", "$::::a::b"), ("n::v", "$n::v"), ("م::a", "$م::a"), ("café::z", "$café::z"),
          ("a::::b", "$a::::b")]
for n, r in shapes:
    pf("E-outer-direct", f"set {n} 3", "", f"set x {r}")
    pf("E-outer-quoted", f"set {n} 3", "", "if 1 \"set x " + r.replace("$", "\\$") + "\"")
    pf("E-outer-infoex", f"set {n} 3", "", f"info exists {n}")
    pf("E-outer-read-in-proc-too", f"set {n} 3", "puts " + r, f"set x {r}")
# E-vars in other forms
dyn = [
 ("dyn-setname", "set v x; set x 3", 'puts [set $v]'),
 ("dyn-evalset", "set x 3", 'eval "set y \\$x"; puts $y'),
 ("dyn-evalset2", "set a:::b 3", 'eval "set y \\$a:::b"; puts $y'),
 ("dyn-upvar", "set x 3", 'upvar 0 x y; puts $y'),
 ("dyn-upvar-q", "set a:::b 3", 'upvar 0 a:::b y; puts $y'),
 ("dyn-info", "set x 3", 'puts [info exists x]'),
 ("dyn-info-locals", "set x 3; set y 4", 'puts [lsort [info locals]]'),
 ("dyn-array", "set arr(k) 3", 'puts [array get arr]'),
 ("dyn-trace", "set x 3", 'trace add variable x read {apply {{n1 n2 op} {puts traced}}}; puts ok'),
 ("dyn-append", "set x 3; append x 4", 'puts [subst {$x}]'),
 ("dyn-incr", "set x 3; incr x", 'if 1 "puts \\$x"'),
 ("dyn-lappend", "set x {}; lappend x 3", 'if 1 "puts \\$x"'),
 ("dyn-unset", "set x 3", 'if 1 "puts \\$x; unset x"; puts [info exists x]'),
 ("dyn-catch-set", "set x 3", 'catch {unset x}; puts [info exists x]'),
 ("dyn-global", "set ::x 1; set x 3", 'puts $::x'),
 ("dyn-global2", "set ::x 1; global x; set x 3", 'puts $::x'),
 ("dyn-namespace-upvar", "set x 3", 'namespace eval a {variable v 1}; puts [set a::v]'),
 ("dyn-uplevel-hash", "set x 3", 'uplevel #0 {puts [info exists x]}'),
 ("dyn-subst-nested", "set x 3; set y x", 'puts [subst {[set $y]}]'),
 ("dyn-subst-nested2", "set x 3", 'puts [subst {[expr {$x + 1}]}]'),
 ("dyn-list", "set x 3", 'puts [list $x $x]'),
 ("dyn-expr-cmd", "set x 3", 'puts [expr {[set x] + 1}]'),
 ("dyn-expr-str", "set x abc", 'puts [expr {"$x" eq "abc"}]'),
 ("dyn-expr-fn", "set x 3", 'puts [expr {max($x, 1)}]'),
 ("dyn-expr-q", "set x 3", 'puts [expr "max(\\$x, 1)"]'),
 ("dyn-switch", "set x 3", 'switch 1 1 "puts \\$x"'),
 ("dyn-switch-b", "set x 3", 'switch 1 {1 {puts $x}}'),
 ("dyn-foreach-body", "set x 3", 'foreach i {1 2} "puts \\$x\\$i"'),
 ("dyn-string-map", "set x 3", 'puts [string map [list a $x] banana]'),
 ("dyn-regsub", "set x 3", 'puts [regsub a banana "<$x>"]'),
 ("dyn-format", "set x 3", 'puts [format %s $x]'),
 ("dyn-after", "set x 3", 'after 0 "puts \\$x"; update; vwait ::never_set_dummy_nonexistent 2>/dev/null' ),
 ("dyn-cmd-subst-dollar", "set x 3", 'puts [string length "$x"]'),
 ("dyn-cmd-name", "proc w {} {return W}", 'puts [w]'),
 ("dyn-var-cmd", "variable vv 3", 'puts $vv'),
 ("dyn-var-cmd-q", "variable a::b::v 3", 'puts $a::b::v'),
 ("dyn-nsvar-eval", "set a::b 3", 'puts [namespace eval a {set b}]'),
 ("dyn-nsvar-eval2", "set a:::b 3", 'puts [namespace eval a {set :b}]'),
]
for tag, setl, body in dyn:
    if tag == "dyn-after":
        continue
    add("E-" + tag, HDR + f"proc PN {{}} {{{setl}; {body}}}\nif {{[catch {{PN}} r]}} {{puts \"ERR: $r\"}} else {{puts \"OK: $r\"}}\n")
# E-84: names whose decoded low byte is a name character under 8.4 (Tcl 8.4 isalnum on the low byte)
# U+0645 م -> 'E' (continues), U+062A ت -> '*' (ends), U+0161 š -> 'a', U+0142 ł -> 'B', U+6570 数 -> 'p',
# U+5909 変 -> TAB (ends), U+00E9 é -> 0xE9 (ends)
n84 = [("م", "$م"), ("م", "$مت"), ("م", "$مم"), ("a", "$aم"), ("a", "$aت"), ("š", "$š"), ("š", "$šx"), ("ł", "$ł"), ("数", "$数"),
       ("変", "$変"), ("é", "$é"), ("caf", "$café"), ("a", "$a\u0301"), ("šł", "$šł"), ("مم", "$مم"), ("a", "$a数"), ("x", "$x変")]
for n, rd in n84:
    for ctx in ("ifq", "evalb", "substq", "plain"):
        if ctx == "ifq": body = 'if 1 "puts \\' + rd + '"'
        elif ctx == "evalb": body = "eval {puts " + rd + "}"
        elif ctx == "substq": body = 'puts [subst "\\' + rd + '"]'
        else: body = "puts " + rd
        add(f"E-84-{ctx}", HDR + f"proc PN {{}} {{set {n} 3; {body}}}\nif {{[catch {{PN}} r]}} {{puts \"ERR: $r\"}} else {{puts \"OK: $r\"}}\n")
# arrays in 8.4 name space
for n, rd in [("م", "$م(k)"), ("a", "$aم(k)"), ("š", "$š(k)"), ("a::م", "$a::م(k)"), ("a:::b", "$a:::b(k)")]:
    add("E-84-array", HDR + f"proc PN {{}} {{set {n}(k) 1; if 1 \"puts \\{rd}\"}}\nif {{[catch {{PN}} r]}} {{puts \"ERR: $r\"}} else {{puts \"OK: $r\"}}\n")
# multiple stores / sinking with colon runs
for n in ["a:::b", "a::::b", "a::b", "::a:::b", "a:", "م", "š"]:
    add("E-sink-colonrun", HDR + f"proc F {{c}} {{set {n} [string length abc]; if {{$c}} \"puts \\${n}\"; return}}\nif {{[catch {{F 1; F 0}} r]}} {{puts \"ERR: $r\"}} else {{puts \"OK: $r\"}}\n")
    add("E-while-colonrun", HDR + f"proc F {{}} {{set {n} 3; set i 0; while {{$i < 2}} \"incr i; puts \\${n}\"}}\nif {{[catch {{F}} r]}} {{puts \"ERR: $r\"}} else {{puts \"OK: $r\"}}\n")
    add("E-loopcarried", HDR + f"proc F {{}} {{set {n} 0; for {{set i 0}} {{$i < 3}} {{incr i}} {{eval \"set {n} \\[expr {{\\${n} + 1}}\\]\"}}; return [eval \"set {n}\"]}}\nif {{[catch {{F}} r]}} {{puts \"ERR: $r\"}} else {{puts \"OK: $r\"}}\n")
# write
idx = open(os.path.join(OUT, "INDEX.txt"), "a")
for k, (tag, t) in enumerate(ex):
    i = start + k
    t = t.replace("PN", "p_%d" % i)
    t += f"puts @@FXEND_{i}@@\n"
    open(os.path.join(OUT, "fx_%04d.tcl" % i), "w").write(f"# fixture {i}: {tag}\n" + t)
    idx.write("fx_%04d %s\n" % (i, tag))
print(len(ex), "extra fixtures")
