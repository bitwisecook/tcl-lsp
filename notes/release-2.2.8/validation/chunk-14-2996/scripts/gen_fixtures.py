#!/usr/bin/env python3
"""Generate differential fixtures for chunk 14 (#2996 / PR #3133)."""
import os, sys
OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)
for f in os.listdir(OUT):
    if f.startswith("fx_"): os.remove(os.path.join(OUT, f))

HDR = "namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}\n"
fx = []  # (tag, body)

def add(tag, text):
    fx.append((tag, text))

# ---- name families (text used verbatim after `set` and after `$`)
KEY = ["x", "::g", "::a::b", "a::b", "a:::b", "a::::b", "::a:::b", "a:", "a::", ":a", "a:b",
       "::::n::v", "م", "متغير", "café", "変数"]
OTHER = ["a1_b2", "a:b:c", "a::b::c", "a:::", "привет", "naïve",
         "e\u0301", "😀", "a::م", "م::a", "αβγ", "a:::b:::c"]

def ctxs(N, sfx=""):
    S = N + sfx
    return {
     "ifq":    f'if 1 "puts \\${S}"',
     "evalb":  f'eval {{puts ${S}}}',
     "evalq":  f'eval "puts \\${S}"',
     "uplb":   f'uplevel 0 {{puts ${S}}}',
     "uplq":   f'uplevel 0 "puts \\${S}"',
     "catq":   f'catch "set ::out \\${S}" r; puts $r',
     "catb":   f'catch {{puts ${S}}} r; puts "r=$r"',
     "substb": f'puts [subst {{${S}}}]',
     "substq": f'puts [subst "\\${S}"]',
     "exprb":  f'puts [expr {{${N} + 1}}]',
     "exprq":  f'puts [expr "\\${N} + 1"]',
     "exprn":  f'puts [expr ${N}+1]',
     "whileq": f'set i 0; while {{$i < 1}} "puts \\${S}; incr i"',
     "forq":   f'for {{set i 0}} {{$i < 1}} {{incr i}} "puts \\${S}"',
     "foreachq": f'foreach e {{1}} "puts \\${S}"',
     "plain":  f'puts ${S}',
     "plainq": f'puts "<${S}>"',
     "nest1":  f'puts "[subst "\\${S}"]"',
     "nest2":  f'eval "eval {{puts \\${S}}}"',
     "nest3":  f'puts [eval "set r \\${S}"]',
     "ifb":    f'if 1 {{puts ${S}}}',
     "setcmd": f'puts [set {N}]',
    }
ALL = list(ctxs("x").keys())
CORE = ["ifq", "evalb", "uplq", "substq", "exprq", "plainq"]

def proc_fx(tag, N, body, pre=None, caller=None, uncaught=False, setline=None):
    pn = "p_%d" % (len(fx) + 1)
    pre = pre or ""
    s = setline if setline is not None else f"set {N} 3"
    t = HDR
    t += f"proc {pn} {{}} {{{pre}{s}; {body}}}\n"
    if uncaught: t += f"{pn}\n"
    else: t += f'if {{[catch {{{pn}}} r]}} {{puts "ERR: $r"}} else {{puts "OK: $r"}}\n'
    add(tag, t)

def top_fx(tag, N, body):
    t = HDR + f"set {N} 3\n{body}\n"
    add(tag, t)

# 1. key names x all contexts (procs)
for N in KEY:
    for c in ALL:
        proc_fx(f"P-{c}", N, ctxs(N)[c], uncaught=(c in ("ifq", "evalb")))
# 2. other names x core contexts
for N in OTHER:
    for c in CORE:
        proc_fx(f"P-{c}", N, ctxs(N)[c])
# 3. top level
for N in KEY + OTHER[:4]:
    for c in ("ifq", "substq"):
        top_fx(f"T-{c}", N, ctxs(N)[c])
# 4. adjacency suffixes
SFX = [".z", "-z", ":z", "::z", "(", "(1)", "[expr 1]", ")", ",", "x", "_"]
for N in ["x", "a:::b", "a::b", "م", "café"]:
    for sfx in SFX:
        for c in ("ifq", "evalb"):
            if c == "evalb" and sfx in ("(", "[expr 1]"):  # unbalanced in braces / needless
                continue
            proc_fx(f"P-{c}+sfx", N, ctxs(N, sfx)[c])
# also bare-name followed by suffix with *both* `set N` and `set Nsfx`
for N in ["a:::b", "a::b", "م", "x"]:
    for sfx in [".z", "-z", ":z", "::z", "_"]:
        proc_fx("P-ifq-neighbour", N, ctxs(N, sfx)["ifq"], setline=f"set {N} 3; set {N}{sfx} 4")
# 5. arrays and braced names
arr = [
 ("arr-lit",  "set a(x) 1", 'if 1 "puts \\$a(x)"'),
 ("arr-var",  "set i x; set a(x) 5", 'if 1 "puts \\$a(\\$i)"'),
 ("arr-eval", "set arr(1) 2", 'eval {puts $arr(1)}'),
 ("arr-na",   "set م(k) 1", 'if 1 "puts \\$م(k)"'),
 ("arr-cafe", "set café(k) 1", 'if 1 "puts \\$café(k)"'),
 ("arr-ns",   "set a::b(k) 1", 'if 1 "puts \\$a::b(k)"'),
 ("arr-gl",   "set ::g(k) 1", 'if 1 "puts \\$::g(k)"'),
 ("arr-3col", "set a:::b(k) 1", 'if 1 "puts \\$a:::b(k)"'),
 ("arr-idx-sub", "set i 1; set v(1) q", 'if 1 "puts \\$v([expr {\\$i}])"'),
 ("arr-idx-var", "set k {x y}; set a(x y) 7", 'if 1 "puts \\$a(\\$k)"'),
 ("arr-sp",   "set a(b c) 1", 'if 1 "puts \\$a(b c)"'),
 ("arr-nonasc-idx", "set a(م) 1", 'if 1 "puts \\$a(م)"'),
 ("brace-sp", "set {a b} 1", 'if 1 "puts \\${a b}"'),
 ("brace-col", "set {a:b} 1", 'if 1 "puts \\${a:b}"'),
 ("brace-ns", "set {a::b} 1", 'if 1 "puts \\${a::b}"'),
 ("brace-3col", "set {a:::b} 1", 'if 1 "puts \\${a:::b}"'),
 ("brace-arr", "set {a(x)} 1", 'if 1 "puts \\${a(x)}"'),
 ("brace-na", "set {م} 1", 'if 1 "puts \\${م}"'),
 ("brace-na2", "set {a م} 1", 'if 1 "puts \\${a م}"'),
 ("brace-gl", "set {::g} 1", 'if 1 "puts \\${::g}"'),
 ("brace-evalb", "set {a b} 1", 'eval {puts ${a b}}'),
 ("brace-arrelem", "set {a b}(c) 1", 'if 1 "puts \\${a b}(c)"'),
 ("brace-arrelem2", "set {a b}(c) 1", 'eval {puts ${a b}(c)}'),
 ("brace-nsarr", "set a::b(c) 1", 'if 1 "puts \\${a::b}(c)"'),
 ("brace-tab", "set {a\tb} 1", 'if 1 "puts \\${a\tb}"'),
 ("brace-brk", "set {a[b} 1", 'eval {puts ${a[b}}'),
 ("empty-brace", "set {} 1", 'if 1 "puts \\${}"'),
]
for tag, s, c in arr:
    proc_fx("P-" + tag, "?", c, setline=s)
    top_fx2 = HDR + s + "\n" + c + "\n"
    add("T-" + tag, top_fx2)
# 6. escapes
esc = [
 ("esc-dollar", "set x 3", 'if 1 "puts \\\\\\$x"'),     # \\\$x -> text \$x
 ("esc-dollar2", "set x 3", 'puts "\\$x"'),
 ("esc-dollar-ev", "set x 3", 'eval "puts \\\\\\$x"'),
 ("esc-brace-dollar", "set x 3", 'puts {$x}'),
 ("esc-lit-in-subst", "set x 3", 'puts [subst {\\$x}]'),
 ("esc-lit-in-subst2", "set x 3", 'puts [subst "\\\\\\$x"]'),
 ("esc-cmd", "set x 3", 'puts [subst {\\[set x\\]}]'),
 ("esc-cmd2", "set x 3", 'if 1 "puts \\[set x\\]"'),
 ("esc-nl", "set x 3", 'if 1 "puts \\\n\\$x"'),
 ("esc-uni", "set x 3", 'if 1 "puts \\u0024x"'),
 ("esc-uni-na", "set م 3", 'if 1 "puts \\u0024م"'),
 ("esc-x24", "set x 3", 'if 1 "puts \\x24x"'),
 ("esc-oct", "set x 3", 'if 1 "puts \\044x"'),
 ("esc-dollar-end", "set x 3", 'if 1 "puts \\$"'),
 ("dollar-alone", "set x 3", 'if 1 "puts \\$ x"'),
 ("dollar-dollar", "set x 3; set y x", 'if 1 "puts \\$\\$y"'),
 ("dollar-paren", "set x 3", 'if 1 "puts \\$(x)"'),
 ("dollar-brack", "set x 3", 'if 1 "puts \\$\\[x\\]"'),
 ("dollar-colon", "set x 3", 'if 1 "puts \\$:x"'),
 ("dollar-2colon", "set x 3; set ::x 4", 'if 1 "puts \\$::x"'),
 ("dollar-colon-only", "set x 3", 'if 1 "puts \\$::"'),
 ("dollar-3colon-only", "set x 3", 'if 1 "puts \\$:::"'),
 ("dollar-na-first", "set م 3", 'if 1 "puts \\$م"'),
 ("dollar-dot", "set x 3", 'if 1 "puts \\$.x"'),
 ("dollar-minus", "set x 3", 'if 1 "puts \\$-x"'),
]
for tag, s, c in esc:
    proc_fx("P-" + tag, "?", c, setline=s)
# 7. optimiser rewrites & code sinking
snk = [
 ("sink-1", "proc F {c} {set x [string length abc]; if {$c} {puts $x}; return}", "F 1; F 0"),
 ("sink-2", "proc F {c} {set x [string length abc]; if {$c} \"puts \\$x\"; return}", "F 1; F 0"),
 ("sink-3", "proc F {c} {set a:::b [string length abc]; if {$c} \"puts \\$a:::b\"; return}", "F 1; F 0"),
 ("sink-4", "proc F {c} {set a:::b [string length abc]; if {$c} {eval {puts $a:::b}}; return}", "F 1; F 0"),
 ("sink-5", "proc F {c} {set م [string length abc]; if {$c} \"puts \\$متغير\"; return}", "F 1; F 0"),
 ("sink-6", "proc F {c} {set م [string length abc]; if {$c} {eval {puts $متغير}}; return}", "F 1; F 0"),
 ("sink-7", "proc F {c} {set x [string length abc]; if {$c} {puts [subst {$x}]} else {puts no}; return}", "F 1; F 0"),
 ("sink-8", "proc F {c} {set a::b [string length abc]; if {$c} \"puts \\$a::b\"; return}", "F 1; F 0"),
 ("sink-9", "proc F {c} {set a: [string length abc]; if {$c} \"puts \\$a:\"; return}", "F 1; F 0"),
 ("sink-10", "proc F {c} {set café [string length abc]; if {$c} \"puts \\$café\"; return}", "catch {F 1} r; puts $r; F 0"),
 ("sink-11", "proc F {c} {set caf 1; set café [string length abc]; if {$c} \"puts \\$café\"; return}", "catch {F 1} r; puts $r; F 0"),
 ("sink-12", "proc F {c} {set x [expr {1+2}]; while {$c} \"puts \\$x; set c 0\"; return}", "F 1; F 0"),
 ("sink-13", "proc F {c} {set x [expr {1+2}]; foreach e {1 2} \"puts \\$x\"; return}", "F 1; F 0"),
 ("sink-14", "proc F {c} {set x [expr {1+2}]; switch $c 1 \"puts \\$x\" default {puts d}; return}", "F 1; F 0"),
 ("sink-15", "proc F {c} {set x [expr {1+2}]; if {$c} {uplevel 0 \"puts \\$x\"}; return}", "F 1; F 0"),
 ("sink-16", "proc F {c} {set a:::b [expr {1+2}]; if {$c} {set r [subst \"\\$a:::b\"]; puts $r}; return}", "F 1; F 0"),
 ("sink-17", "proc F {c} {set a:::b 5; set a:::b 6; if {$c} \"puts \\$a:::b\"; return}", "F 1; F 0"),
 ("sink-18", "proc F {} {set a:::b 5; set r [eval \"set z \\$a:::b\"]; return $r}", "puts [F]"),
 ("sink-19", "proc F {} {set a:::b 5; return [expr \"\\$a:::b * 2\"]}", "puts [F]"),
 ("sink-20", "proc F {} {set a:::b 5; return [expr {$a:::b * 2}]}", "puts [F]"),
 ("sink-21", "proc F {} {set م 5; return [expr {$م * 2}]}", "catch {F} r; puts $r"),
 ("sink-22", "proc F {} {set م 5; return [expr \"\\$م * 2\"]}", "catch {F} r; puts $r"),
 ("sink-23", "proc F {} {set x 5; set y 6; return [expr \"\\$x + \\$y\"]}", "puts [F]"),
 ("sink-24", "proc F {} {set x 5; set x 6; return [eval {set x}]}", "puts [F]"),
 ("sink-25", "proc F {} {set dead 1; set live 2; return [eval \"set live\"]}", "puts [F]"),
 ("sink-26", "proc F {} {set long_variable_name 5; return [eval \"expr \\$long_variable_name\"]}", "puts [F]"),
 ("sink-27", "proc F {} {set long_variable_name 5; return [subst \"\\$long_variable_name\"]}", "puts [F]"),
 ("sink-28", "proc F {long_param} {return [subst \"\\$long_param\"]}", "puts [F 4]"),
 ("sink-29", "proc F {long_param} {return [uplevel 0 {set long_param}]}", "set long_param 8; puts [F 4]"),
 ("sink-30", "proc F {long_param} {upvar 0 long_param q; return $q}", "puts [F 4]"),
 ("sink-31", "proc F {long_param} {return [expr {$long_param + 1}]}", "puts [F 4]"),
 ("sink-32", "proc F {} {set vvv 3; set r {}; foreach e {1 2} \"lappend r \\$vvv\"; return $r}", "puts [F]"),
 ("sink-33", "proc F {} {set vvv 3; set wwv 4; return [subst {$vvv$wwv}]}", "puts [F]"),
 ("sink-34", "proc F {} {set vvv 3; return \"${vvv}x\"}", "puts [F]"),
 ("sink-35", "proc F {} {set vvv 3; return [eval {set vvv}]}", "puts [F]"),
 ("sink-36", "proc F {} {set vvv 3; return [eval \"set vvv\"]}", "puts [F]"),
 ("sink-37", "proc F {} {set vvv 3; return [info exists vvv]}", "puts [F]"),
 ("sink-38", "proc F {} {set vvv 3; return [lsort [info locals]]}", "puts [F]"),
 ("sink-39", "proc F {} {set vvv 3; set a(vvv) 4; return [subst {$a(vvv)}]}", "puts [F]"),
 ("sink-40", "proc F {} {set vvv 3; set a(b) 4; return [subst \"\\$a(b)\"]}", "puts [F]"),
]
for tag, d, call in snk:
    add("S-" + tag, HDR + d + "\n" + f'if {{[catch {{{call}}} r]}} {{puts "ERR: $r"}} else {{puts "OK: $r"}}\n')
# 8. relative / global namespace shapes inside procs (for #3134 characterisation)
ns = [
 ("rel1", "set a::b 3", "puts [set a::b]"),
 ("rel2", "set a::b 3", 'if 1 "puts \\$a::b"'),
 ("rel3", "set a::b 3", "puts $a::b"),
 ("rel-deep", "set a::b::c::d 3", "puts $a::b::c::d"),
 ("rel-nested-ns", "namespace eval a {proc q {} {set b::c 3; puts $b::c}}; q", ""),
 ("abs1", "set ::a::b 3", "puts $::a::b"),
 ("abs2", "set ::a::b 3", 'if 1 "puts \\$::a::b"'),
 ("abs3", "set ::::a::b 3", 'if 1 "puts \\$::::a::b"'),
 ("glob1", "set ::g 3", 'if 1 "puts \\$::g"'),
 ("glob2", "set ::g 3", 'puts $g'),
 ("glob3", "global g; set g 3", 'if 1 "puts \\$g"'),
 ("glob4", "global g; set g 3", 'puts $::g'),
 ("var1", "variable zz; set zz 3", 'if 1 "puts \\$zz"'),
 ("upv1", "upvar #0 gg v; set v 3", 'puts $gg'),
 ("a3-1", "set a:::b 3", 'puts [set a:::b]'),
 ("a3-2", "set a:::b 3", 'puts $a:::b'),
 ("a3-3", "set a:::b 3", 'puts [expr {$a:::b}]'),
 ("a3-4", "set a:::b 3", 'puts [info exists a:::b]'),
 ("a3-5", "set a:::b 3", 'puts [subst {$a::: b}]'),
 ("a3-6", "set a:::b 3; set a::b 4", 'if 1 "puts \\$a:::b; puts \\$a::b"'),
 ("a3-7", "set a:::b 3; set a::b 4", 'if 1 "puts \\$a::b"'),
 ("a3-8", "set a:::b 3; set a::b 4", 'if 1 "puts \\$a:::b"'),
 ("a3-9", "set a::b 3; set a: 4", 'if 1 "puts \\$a:b"'),
 ("a3-10", "set a: 5; set a 6", 'if 1 "puts \\$a:"'),
]
for tag, s, c in ns:
    if tag == "rel-nested-ns":
        add("N-" + tag, HDR + "if {[catch {namespace eval a {proc q {} {set b::c 3; puts $b::c}}; a::q} r]} {puts \"ERR: $r\"} else {puts \"OK: $r\"}\n")
        continue
    proc_fx("N-" + tag, "?", c, setline=s)
    add("NT-" + tag, HDR + s + "\n" + c + "\n")

# write
for i, (tag, t) in enumerate(fx, 1):
    # make proc names unique by id: rewrite p_<n> ids -> p_<i>
    import re
    t = re.sub(r"\bp_\d+\b", "p_%d" % i, t)
    t += f"puts @@FXEND_{i}@@\n"
    with open(os.path.join(OUT, "fx_%04d.tcl" % i), "w") as fh:
        fh.write(f"# fixture {i}: {tag}\n" + t)
with open(os.path.join(OUT, "INDEX.txt"), "w") as fh:
    for i, (tag, t) in enumerate(fx, 1):
        fh.write("fx_%04d %s\n" % (i, tag))
print(len(fx), "fixtures")
