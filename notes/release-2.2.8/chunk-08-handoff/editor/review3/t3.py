import sys; sys.path.insert(0,'/tmp/claude-0/s/409314351984/scratchpad/review3')
from lsp import *
c=L(sys.argv[1])
U="set c [string le|abc]\n"
for n in range(4):
  print('rep',comp(c,"proc p {} {uplevel 1 {rename ::string {}}}\n"+U),comp(c,"proc p {} {uplevel 1 {rename string {}}}\n"+U))
W=lambda b:"when HTTP_REQUEST {\n"+b+"\n}\n"
cases=["--rebind2",
(0,"proc p {} {puts [uplevel 1 {rename string {}}]}\n"+U),(0,"proc p {} {return [uplevel 1 {proc ::string {a b} {}}]}\n"+U),(0,"oo::class create C {constructor {} {proc ::string {a b} {}}}\n"+U),(0,"oo::class create C {method m {} {rename ::string {}}}\n"+U),(0,"oo::class create C {destructor {rename ::string {}}}\n"+U),(0,"oo::class create C\noo::define C method m {} {rename ::string {}}\n"+U),
(0,"apply {{} {rename string {}}}\n"+U),(0,"puts [apply {{} {proc string {a b} {}}}]\n"+U),(0,"puts [eval {rename string {}}]\n"+U),(0,"puts [catch {rename string {}}]\n"+U),(0,"puts [namespace eval :: {rename string {}}]\n"+U),(0,"if {[catch {rename string {}}]} {}\n"+U),(0,"eval \"rename string {}\"\n"+U),(0,"eval \"rename string mystr\"\n"+U),(0,"uplevel #0 \"rename string {}\"\n"+U),(0,"namespace eval :: \"rename string {}\"\n"+U),(0,"eval {rename string mystr; proc string args {mystr {*}$args}}\n"+U),(0,"if 1 \"rename string {}\"\n"+U),(0,"catch \"rename string {}\"\n"+U),
(0,"proc r {n} {rename $n {}}\nr string\n"+U),(0,"set cmd string\nproc ${cmd} {a b} {}\n"+U),(0,"proc \"string\" {a b} {}\n"+U),(0,"proc str\\ing {a b} {}\n"+U),(0,"proc ::string {a b} {}\n"+U),(0,"interp alias {} ::string {} foo\n"+U),(0,"lmap x {1} {rename string {}}\n"+U),(0,"foreach x {1} {rename string {}}\n"+U),(0,"switch a {a {rename string {}}}\n"+U),(0,"switch -- $x a {rename string {}}\n"+U),(0,"proc unknown args {rename string {}}\n"+U),(0,"interp invokehidden {} rename string {}\n"+U),(0,"interp eval {} rename string {{}}\n"+U),(0,"interp eval {} {rename string {}}\n"+U),(0,"interp expose {} foo string\n"+U),(0,"puts \"[rename string {}]\"\n"+U),(0,"proc p {} {eval {proc string {a b} {}}}\n"+U),(0,"namespace eval n {proc ::string {a b} {}}\n"+U),(0,"set l [list rename string {}]\neval $l\n"+U),(0,"tcl::mathfunc::abs 1\n[list rename] string {}\n"+U),(0,"::rename string {}\n"+U),(0,"if 1 {\n[subst rename] string {}\n}\n"+U),(0,"coroutine c apply {{} {rename string {}}}\n"+U),(0,"subst {[rename string {}]}\n"+U),
(0,"puts [eval {uplevel #0 {rename string {}}}]\n"+U),(0,"puts [if {1} {rename string {}}]\n"+U),(0,"puts [eval [list rename string {}]]\n"+U),(0,"puts [eval {rename} string {{}}]\n"+U),(0,"snit::type T {constructor {} {rename ::string {}}}\n"+U),
"--relns",
(0,"namespace eval n {eval \"proc string {a b} {}\"\nset c [string le| abc]}\n"),(0,"namespace eval n {puts [apply {{} {proc string {a b} {}} ::n}]\nset c [string le| abc]}\n"),(0,"namespace eval n {proc string {a b} {}}\nproc p {} {uplevel 1 {set c [string le| abc]}}\n"),
(0,"namespace eval n {proc ini {} {uplevel 1 {proc string {a b} {}}}\nini\nset c [string le| abc]}\n"),
(1,"source x.tcl\n"+U),(1,"package require foo\n"+U),(1,"$obj foo\n"+U),(1,"set r [$obj foo]\n"+U),(1,"proc a {} {}\nproc a {} {}\n"+U),(1,"oo::class create C {method m {} {my $x}\nmethod n {} {set c [string le| abc]}}\n"),(1,"oo::class create C {method m {} {uplevel 1 $x}\nmethod n {} {set c [string le| abc]}}\n"),(1,"proc m {n} {proc $n {} {}}\n"+U),
]
ir=["--irules",
(1,W("set c [string le|abc]")),(0,W("eval {set c [string le| abc]}")),(0,W("log local0. [eval {set c [string le| abc]}]")),(0,W("eval $x\nset c [string le| abc]")),(0,W("log local0. [eval {set x 1}]\nset c [string le| abc]")),(0,W("log local0. $a([eval {set x 1}])\nset c [string le| abc]")),(0,W("if {$a([eval {set x 1}]) > 1} {}\nset c [string le| abc]")),(0,W("if {$a([eval {set x 1}] > 1} {}\nset c [string le| abc]")),(0,W("if {$a([string le| [eval {set x}]} {}")),(0,W("if {$a([eval {set x [string le|} {}")),(0,W("if {$a([eval {set x [string le|}]} {}")),(1,W("if {$a([string le|} {}")),(1,W("if {$a([string le|) > 1} {}")),(0,W("if {$a([eval foo} {}\nset c [string le| abc]")),(0,W("uplevel #0 {set c [string le| abc]}")),(0,W("set c [string le| abc]")+W("eval $x")),(0,W("set c [string le| abc]")+"proc p {} {if {$a([eval foo} {}}\n"),(0,W("set c [string le| abc]")+W("if {$a([eval foo} {}")),(0,W("set c [string le| abc]")+W("if {\"$a([eval foo\" eq 1} {}")),(0,W("set c [string le| abc]")+W("if {$a([subst $x][eval foo) > 1} {}")),(0,W("set c [string le| abc]")+W("if {[eval foo} {}")),(0,W("set c [string le| abc]")+W("if {(((($a([eval foo} {}")),
]
for g,lang in ((cases,'tcl'),(ir,'tcl-irule')):
 for x in g:
  if isinstance(x,str): print(x); continue
  r,dt=comp(c,x[1],lang); print('ok ' if r==bool(x[0]) else 'BAD',r,round(dt,2),repr(x[1]),flush=True)
