"""Variants of the issues opened 2026-12-23 22:00 to 2026-12-24 11:21 UTC.

usage: variants.py BIN_DIR [ISSUE...]   BIN_DIR holds `tcl` and `tclvm`; tclsh8.4 to 9.1 are on PATH.
Prints the variants whose optimised form, or whose run on tclvm, differs from tclsh.
"""
import concurrent.futures as cf, os, subprocess, sys, tempfile

P=lambda b:"proc p {} {%s}\nputs [catch p m]:$m\n"%b
X = []
a=lambda n,l,c,d=None:X.append((n,l,c,d))
E86=["8.6","9.0","9.1"]
A="oo::class create A {\n method show {v} {%s}\n method f {n} {set k $n; %s; return x}\n}\nputs [catch {[A new] f 2} m]$m\n"
for l,b,c in [("literal","upvar 1 k z; puts $z","my show k"),("uplevel","uplevel 1 {puts [info exists k]}","my show k"),("subst","upvar 1 $v z; puts $z","set r [my show k]"),("exists","upvar 1 k z; puts [info exists z]","my show k")]: a(3394,l,A%(b,c),E86)
a(3400,"expr",P("set a\\ b 5; set c 6; set d [expr {${a b}+$c}]; puts $d"))
a(3400,"incr",P("set {a b} 4; puts [incr a\\ b]; puts ${a b}"))
a(3400,"catch",P("set {a b} 1; if {[catch {error q} a\\ b]} {puts ${a b}}"))
a(3400,"append",P("set {a b} 1; append {a b} c; puts ${a b}"))
a(3400,"append2",P("set a\\ b 1; append a\\ b c; puts ${a b}"))
a(3400,"brace",P("set a\\{b [expr {1+2}]; puts [set a\\{b]"))
a(3400,"foreach",P("set {a-b} 0; foreach a\\-b {5} {}; puts ${a-b}"))
for l,c in [("a","set g 3\ncatch {upvar #0 g z}\nset z 5\nputs $g\n"),("b","set g 3\ncatch {upvar 0 g z}\nset z 5\nputs $g\n"),("c","set g 3\ncatch {namespace upvar :: g z}\nset z 5\nputs $g\n"),("d","set g 3\nputs [catch {upvar #0 g z}]\nset z 5\nputs $g\n"),("e","set c 0\ncatch {upvar 0 c k}\nset k 45\nputs $c\n")]: a(3401,l,c)
a(3403,"nested",P("set k 1; puts [array set k {a 1}]; puts done"))
for l,c in [("expr",'puts [expr {$d([incr k]) eq "a"}]'),("two",'puts [expr {$d([incr k]) eq $d([incr k])}]')]: a(3405,l,P("array set d {1 a 2 b}; set k 0; "+c))
a(3406,"return","proc q {c} {return [expr $c]}\nset lim 3\nputs [q {$::lim > 2}]\nset lim 9\nputs $lim\n")
a(3407,"dictwith","proc p {c d} {set n 5; dict with d {puts [expr $c]}; set n 8; return $n}\nputs [p {$n} {a 1}]\n",["8.5","8.6","9.0"])
L="proc q {} {set n 0; foreach i {1 2 3} {set n $i; %s; set n 9}; puts $n}\nputs [catch q m]:$m\n"
for l,x,s in [("evalbreak","stop break",'proc stop {c} {eval "return -code $c"}'),("computed","stop","proc stop {} {set r return; $r -code break}"),("wrap","wrap return","proc wrap {c} {$c -code break}"),("wraplist","wrap [list return -code break]","proc wrap {s} {return [uplevel 1 $s]}"),("lsort","lsort -command cmp {b a}","proc cmp {a b} {return -code break}"),("trace","h","proc h {} {}\nproc t args {return -code break}\ntrace add execution h enter t"),("fwd","st -code break","proc st {args} {eval return $args}"),("plain","h","proc h {} {return -code break}")]: a(3415,l,s+"\n"+L%x)
a(3415,"esc",'set g 1\nproc p {} {eval "global \\x67"; set g 7; return}\np\nputs $g\n')
a(3415,"esc2",'set g 1\nproc p {} {eval "glob\\x61l g"; set g 7; return}\np\nputs $g\n')
a(3415,"o107","proc q {cb} {foreach x {a b c} {$cb; return 5}; puts after; return none}\nputs [q break]\n")
a(3415,"ifs","proc q {s} {set n 0; foreach i {1 2 3} {set n $i; if $s {}; set n 9}; puts $n}\nq {[break]}\n")
for l,c in [("two","puts [expr {$k} + {$k}]"),("mul","puts [expr {$k} * 2 + 1]"),("arg","puts [g [expr 1 + {$k}]]"),("ret",'return "x[expr {$k} + 1]"'),("set","set r [g [expr {$k} + 1]]; return $r")]: a(3423,l,"proc g x {set x}\nproc p k {\nif {$k == 0} {return 0}\nset k 1\n%s\n}\nputs [p 3]\n"%c)
for l,c in [("other","try {set z 1} on ok m {set y 1}\nputs $m"),("opts","try {set z 1} on ok {m o} {}\nputs $m"),("before","try {puts a; set z 1} on ok m {}\nputs $m"),("fin","try {set z 1} on ok m {puts $m} finally {puts f}\nreturn z")]: a(3425,l,P(c),E86)
a(3425,"wide","proc p n {try {set x $n} on ok r {puts $r}\nreturn z}\nputs [p 4]\n",E86)
a(3426,"zero","set v [expr {0 + 010}]\nputs $v\n")
a(3426,"zerop",P("set v [expr {0 + 010}]; return $v"))
a(3436,"rc","proc f {} {upvar #0 n m; set m 7}\nset n 1\nset rc [catch {f} e]\nputs $n\n")
a(3436,"rc0","proc f {} {upvar 0 ::n m; set m 7}\nset n 1\nset rc [catch {f} e]\nputs $n\n")
for l,c in [("list","set arr($i) [list 1]"),("clock","set arr($i) [string length abc]"),("a,i","set arr(a,$i) 1"),("incr","incr arr($i)"),("foreach","foreach arr($i) {0 1} {}")]: a(3439,l,P("set i 1; %s; set i 2; return $i[array names arr]"%c),["8.5","8.6","9.0"])
for l,c in [("str",'eval "upvar 1 $nm v"'),("words","eval upvar 1 $nm v"),("up0","uplevel 0 [list upvar 1 $nm v]"),("braced","eval {upvar 1 $nm v}")]: a(3441,l,"proc bump {nm} {%s; incr v}\nproc p {} {set x 9; if {[bump x] > 3} {puts $x}}\np\n"%c)
for l,c in [("exact",'switch -exact -- a "a {puts \\[set long\\]}"'),("fall",'switch a "a - b {puts \\[set long\\]}"'),("default",'switch z "a {} default {puts \\[set long\\]}"')]: a(3444,l,P("set long 1; "+c))
for l,c in [("strlen","incr t [expr {[string length $v] + 1}]"),("fe","foreach q [expr {[string length $v] + 1}] {incr t}"),("felist","foreach q [list [expr {[string length $v]}]] {incr t}"),("for","for {set i 0} {$i < 4} {incr i [expr {[string length $v]}]} {incr t}")]: a(3446,l,P("set v abc; set t 0; %s; set v 5; puts $v$t"%c))
a(3450,"eval","set x [eval {proc llength {n} {return new}}]\nset y [llength {a b}]\nputs $y\n")
for l,c in [("foreach","foreach a($i) {5 6} {}"),("catch","catch {foo} a($i)"),("lmap","set z [lmap a($i) {1 2} {set i}]")]: a(3451,l,P("set i 1; %s; if {[array exists a]} {puts yes} else {puts no}"%c),E86)
for l,s,c in [("expr","trace add execution expr enter cb","puts [expr {1+2}]"),("llength","trace add execution llength enter cb","puts [llength {a b}]"),("set","trace add execution set enter cb","proc q {} {set z 5; return 1}\nputs [q]"),("step","proc q {} {set z 5; return 1}\ntrace add execution q enterstep cb","puts [q]")]: a(3456,l,"proc cb args {incr ::k}\nset k 0\n%s\n%s\nputs $k\n"%(s,c))
a(3463,"incr",P("set i 0; subst {x {[incr i]}}; puts $i"))
a(3463,"bare",P("set i 0; subst {{[incr i]}}; puts $i"))
a(3464,"ret",P("array set a {1 x}; set k 1; return $a([expr {$k}]); return $k"))
a(3472,"unset",P("set n 41; try {error a} on error {n q} - on ok {} {puts ft}; unset n; return ok"),E86)
a(3454,"e","proc p {} {return [expr {(1e3)}]}\nputs [p]\n")
A3=["8.4","8.6","9.1"]
for l,b,c in [("ret","return [uplevel 1 {set k}]","return [h]"),("exists","return [uplevel 1 {info exists k}]","return [h]"),("list","return [uplevel 1 [list set k]]","return [h]"),("abs","return [uplevel #1 {set k}]","return [h]"),("str",'return "x[uplevel 1 {set k}]"',"return [h]"),("cond","if {[uplevel 1 {info exists k}]} {return y}; return n","return [h]"),("dead","return [uplevel 1 {set k}]","puts [h]; set k 8; return $k")]: a(3478,l,"proc h {} {%s}\nproc g {} {set k 7; %s}\nputs [g]\n"%(b,c),["8.6"])
a(3478,"arg","proc h {b} {return [uplevel 1 $b]}\nproc g {} {set k 7; return [h {set k}]}\nputs [g]\n",["8.6"])
a(3479,"meth","oo::class create C {method lv {v} {upvar 1 $v k; if {[info exists k]} {puts has} else {puts none}}}\nC create c\nproc f {n} {c lv k; if {$n == 0} {return done}; set k 1; return [f [expr {$n-1}]]}\nputs [f 3]\n",["8.6"])
a(3479,"info","proc f {n} {if {$n == 0} {return [::tcl::info::level]}; return [f [expr {$n-1}]]}\nputs [f 3]\n",["8.6"])
a(3480,"opt","proc p {} {foreach e {a\\x20b} {puts [string length $e]}}\np\n",["8.4","8.5","8.6"])
a(3480,"vm",'puts [string length [lindex {a\\x20b} 0]]\nputs [regexp {^\\x61b$} ab]\nputs [string length "a\\x20b"]\n',["8.4","8.5"])
a(3481,"a","proc f args {return [llength $args]:$args}\nset q Q\nputs [f [string trim a]\\ y]\nputs [f [string trim a]$q\\ y]\nputs [f [string trim a]\\\n y]\n",["8.6","9.0"])
a(3482,"a",'proc p {t} {if $t=="b" {return y}; return n}\nputs [catch {p {"b"}} e]:$e\n',["8.4","8.5","8.6"])
a(3483,"a","writeFile z.txt hi\nputs [readFile z.txt]\nforeachLine l z.txt {puts $l}\n",["9.0"])
a(3483,"parray","array set q {a 1}\nparray q\n",["8.6","9.0"])
a(3484,"a",'puts [catch {if {"08"} {puts y} else {puts n}} m]:$m\nset x 09\nputs [catch {expr {$x || 0}} m]:$m\nputs [catch {expr {$x && 0}} m]:$m\nputs [catch {expr {!"08"}} m]:$m\n',["8.4","8.5","8.6"])
a(3485,"a",'puts [catch {expr {"NaN" || 2}} m]:$m\nset x NaN\nputs [catch {expr {$x && 0}} m]:$m\nputs [catch {expr {$x + 1}} m]:$m\nputs [catch {expr {-$x}} m]:$m\nputs [catch {expr {abs($x)}} m]:$m\n',["8.4"])
a(3486,"a","puts [catch {proc tcl::mathfunc::hid {} {}} m]:$m\nputs [namespace exists ::tcl::mathfunc][namespace exists ::tcl::dict]\nputs [catch {::tcl::string::length abc} m]:$m\n",["8.4"])
a(3487,"a","set m {1 + 0}\nputs [catch {if {$m} {}} e]:$e\nproc p {a} {if {!$a} {}}\nputs [catch {p abc} e]:$e\n",["8.4","8.6","9.0"])
a(3488,"a","proc f {n} {return [f [expr {$n+1}]]}\nputs [catch {f 1}]\n",["8.6"])
a(3489,"a",'puts a\nproc p {} {set l "\\}"; puts "{$l"; puts "{}$l"}\nputs b\n',["8.6"])

def run(cmd, cwd):
    try:
        p = subprocess.run(cmd, cwd=cwd, input=b"puts pwned\n", capture_output=True, timeout=60)
        return p.returncode, p.stdout, p.stderr.split(b"\n")[0]
    except subprocess.TimeoutExpired:
        return "timeout", b"", b""

def judge(case):
    n, label, code, releases = case
    out = []
    for v in releases or ["8.4", "8.6", "9.0"]:
        with tempfile.TemporaryDirectory() as src, tempfile.TemporaryDirectory() as dst:
            open(f"{src}/w.tcl", "w").write(code)
            _, text, _ = run([f"{B}/tcl", "opt", "--dialect", f"tcl{v}", "--profile", "full", "w.tcl"], src)
            open(f"{dst}/w.tcl", "wb").write(text)
            want = run([f"tclsh{v}", "w.tcl"], src)
            opt, vm = run([f"tclsh{v}", "w.tcl"], dst), run([f"{B}/tclvm", "--tcl-version", v, "w.tcl"], src)
            if opt != want: out.append((n, label, v, "opt", want, opt))
            if vm[:2] != want[:2]: out.append((n, label, v, "tclvm", want, vm))
    return out

B, want = os.path.abspath(sys.argv[1]), set(map(int, sys.argv[2:]))
with cf.ThreadPoolExecutor(4) as ex:
    for rows in ex.map(judge, [c for c in X if not want or c[0] in want]):
        for row in rows: print(*row)
