import sys; sys.path.insert(0,'/tmp/claude-0/s/409314351984/scratchpad/review3')
from lsp import *
c=L(sys.argv[1])
cases=["--eval",
(1,"::eval {set c [string le| abc]}\n"),(1,"eval \\\n{set c [string le| abc]}\n"),(0,"eval \"set c {[string le| abc]}\"\n"),(1,"eval \"set c [string le| abc]\"\n"),(1,"eval [string le| abc]\n"),(1,"puts [eval [string le| abc]]\n"),(1,"puts [eval \"[string le| abc]\"]\n"),(0,"puts [eval \"set c {[string le| abc]}\"]\n"),
(0,"eval {set c {[string le| abc]}}\n"),(0,"eval {*}{set c [string le| abc]}\n"),(0,"eval {*}{{set c [string le| abc]}}\n"),(0,"puts [eval {*}{{set c [string le| abc]}}]\n"),(0,"puts [eval {set c [string le| abc]} {}]\n"),
(1,"eval {set c [string le|}\n"),(1,"eval {eval {eval {set c [string le| abc]}}}\n"),(1,"puts [eval {if {[string le| abc]} {}}]\n"),(1,"puts [eval {foreach x $y {set c [string le| abc]}}]\n"),
(1,"eval {proc q {} {return [string le| abc]}}\n"),(1,"namespace eval n {eval {set c [string le| abc]}}\n"),(1,"puts [namespace eval n {eval {set c [string le| abc]}}]\n"),
(1,"oo::class create C {method m {} {eval {set c [string le| abc]}}}\n"),(1,"uplevel 1 {eval {set c [string le| abc]}}\n"),(1,"apply {{} {eval {set c [string le| abc]}}}\n"),(1,"eval {uplevel 1 {set c [string le| abc]}}\n"),
(0,"puts [eval {proc string {a b} {}}]\neval {set c [string le| abc]}\n"),(0,"rename eval {}\neval {set c [string le| abc]}\n"),(0,"rename eval {}\nputs [eval {set c [string le| abc]}]\n"),(0,"namespace eval n {proc eval {a} {}\neval {set c [string le| abc]}}\n"),(0,"namespace eval n {proc eval {a} {}\nputs [eval {set c [string le| abc]}]}\n"),
(0,"# tcl-lsp: stub eval {x}\neval {set c [string le| abc]}\n"),(0,"# tcl-lsp: stub string {x}\nset c [string le| abc]\n"),(0,"interp eval {} {set c [string le| abc]}\n"),
(1,"eval {\r\n  set c [string le| abc]\r\n}\r\n"),(1,"eval {set é 1; set c [string le| abc]}\n"),(1,"eval { # c\n set c [string le| abc]}\n"),(0,"eval {# [string le| abc]\n}\n"),(1,"eval {set x 1\\\n; set c [string le| abc]}\n"),(1,"eval {set c \"[string le| abc]\"}\n"),(1,"eval {set a([string le|) 1}\n"),(1,"eval {puts $a([string le| x)}\n"),
"--openidx",
(1,"if {$a([string le|} {}\n"),(1,"if {!$a([string le|} {}\n"),(1,"if {![info exists x] && $a([string le|} {}\n"),(1,"if {$x eq \"y\" && $a([string le|} {}\n"),(1,"if {((($a([string le|} {}\n"),(1,"if {(((($a([string le|} {}\n"),(1,"if {(((((($a([string le|} {}\n"),(1,"if {[foo] == $a([string le|} {}\n"),(1,"puts [expr {max(1, min(2, abs($a([string le|}]\n"),(1,"puts [expr {max(1, min(2, (abs($a([string le|}]\n"),
(1,"puts [expr {($x ? $a([string le|}]\n"),(1,"puts [expr {(1 + ($x ? $a([string le|}]\n"),(1,"puts [expr {\"x $a([string le|}]\n"),(1,"puts [expr {(\"x $a([string le|}]\n"),(1,"puts [expr {((\"x $a([string le|}]\n"),(1,"puts [expr {abs(\"x $a([string le|\")}]\n"),(1,"puts [expr {\"$b $a([string le|\"}]\n"),(1,"puts [expr {$x ? \"$a([string le|}]\n"),
(1,"if {$a($b([string le|} {}\n"),(1,"if {$a([string le|)} {}\n"),(1,"if {$a([string le|) == 1 && $b(x) == 2} {}\n"),(1,"if {$a([string le|] == 1} {}\n"),(1,"if {$a([string le| == 1} {}\n"),
(1,"if {$x == 1 &&\n    $a([string le|\n} {}\n"),(1,"if {$x == 1 &&\r\n    $a([string le|\r\n} {}\r\n"),(1,"if {$é && $a([string le|} {}\n"),(1,"if {\"é😀\" eq $a([string le|} {}\n"),(1,"if {$a(é[string le|} {}\n"),(1,"if {$a([string le| } {}\n"),
(0,"if {$x == {$a([string le|}} {}\n"),(0,"if {{a} {b} $a([string le|} {}\n"),(0,"if {$x $a([string le|} {}\n"),(0,"if {foo $a([string le|} {}\n"),(0,"if {foo bar$a([string le|} {}\n"),(0,"if {\\$a([string le|} {}\n"),(0,"if {\"\\$a([string le|} {}\n"),(0,"if {$a(\\[string le|} {}\n"),(0,"if {${a}([string le|} {}\n"),(0,"if {\"a\" \"$a([string le|} {}\n"),
(0,"puts {$a([string le|}\n"),(0,"set x {$a([string le|}\n"),(0,"if {# $a([string le|} {}\n"),
(1,"while {$i < $a([string le|} {}\n"),(1,"for {set i 0} {$i < $a([string le|} {incr i} {}\n"),(1,"if {$x in $a([string le|} {}\n"),(1,"if {1} {} elseif {$a([string le|} {}\n"),(1,"puts [expr {[expr {$a([string le|}]}]\n"),(1,"puts [expr {[lindex $a([string le|] 0]}]\n"),(1,"if {[llength $a([string le|} {}\n"),(1,"if {[foo $a([string le|)]} {}\n"),(1,"if {[string le|} {}\n"),(1,"if {$x && [string le|} {}\n"),(1,"if {[string le|]} {}\n"),
(1,"if {$x == -$a([string le|} {}\n"),(1,"if {$x == int($a([string le|} {}\n"),(1,"if {$x && rand() < $a([string le|} {}\n"),(1,"if {[a] &&\\\n $a([string le|} {}\n"),
"--misc",(0,"|"),(0,"if {$a(|"),(0,"if {$a(|} {}"),(0,"eval {|"),(0,"eval {}|"),(1,"eval {set c [string le|"),(1,"if {$a([string le|"),
]
for x in cases:
    if isinstance(x,str): print(x); continue
    r,dt=comp(c,x[1]); print('ok ' if r==bool(x[0]) else 'BAD',r,round(dt,2),repr(x[1]),flush=True)
