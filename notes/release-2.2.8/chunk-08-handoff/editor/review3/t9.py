import sys; sys.path.insert(0,'/tmp/claude-0/s/409314351984/scratchpad/review3')
from lsp import *
c=L(sys.argv[1]);M="oo::class create C {method n {} {set c [string le| abc]}}\n"
for s in [M,"proc p {x} {uplevel 1 $x}\n"+M,"proc p {x} {eval $x}\n"+M,"$obj foo\n"+M,"proc p {x} {$x foo}\n"+M,"source x.tcl\n"+M,"proc p {} {uplevel 1 {set y 1}}\n"+M,
 "oo::class create C {method m {} {rename ::string {}}\nmethod n {} {set c [string le| abc]}}\n","proc p {} {puts [eval {rename string {}}]}\n"+"set c [string le| abc]\n"]:
    print(comp(c,s)[0],repr(s))
