import sys; sys.path.insert(0,'/tmp/claude-0/s/409314351984/scratchpad/review3')
from lsp import *
c=L(sys.argv[1]); W=lambda b:"when HTTP_REQUEST {\n"+b+"\n}\n"; G="\nset c [string le| abc]"
for s in ["uplevel #0 $x"+G,"uplevel #0 {proc string {a b} {}}"+G,"uplevel #0 {rename string {}}"+G,"uplevel 1 {set x 1}"+G,"$x string {}"+G,"interp eval {} $x"+G,"subst $x"+G,"namespace eval :: $x"+G,"apply $x"+G]:
    print(repr(s),comp(c,W(s),'tcl-irule'))
for s in [W(G)+"proc p {} {if {$a([eval foo]) } {}}\n",W(G)+"proc p {} {puts $a([eval foo])}\n",W(G)+"proc p {} {puts [eval foo]}\n",W(G)+"proc p {} {if {$b && $a([eval foo])} {}}\n",W(G)+W("if {(((($a([eval foo])))) } {}")]:
    print(repr(s),comp(c,s,'tcl-irule'))
