import sys; sys.path.insert(0,'/tmp/claude-0/s/409314351984/scratchpad/review3')
from lsp import *
c=L(sys.argv[1])
def T(n,src,lang='tcl'):
    r,dt=comp(c,src,lang,t=100); print(n,r,round(dt,2),'alive',c.p.poll(),flush=True)
for n in (1000,4000,16000):
    T('or-chain %d'%n,"if {"+"$x || "*n+"$a([string le|} {}\n")
    T('or-chain closed %d'%n,"if {"+"$x || "*n+"$a([string le|])} {}\n")
for n in (50,200,1000,5000): T('nested idx $a( %d'%n,"if {"+"$a("*n+"[string le|} {}\n")
for n in (50,200,1000): T('paren %d'%n,"if {"+"("*n+"$a([string le|} {}\n")
for n in (10,40,100,400):
    T('nested [expr {$a( %d'%n,"if {"+"$a([expr {"*n+"$a([string le|"+"}"*n+"} {}\n")
    T('nested open [expr {$x||[expr %d'%n,"if {"+"$x || [expr {"*n+"$a([string le|"+"}]"*n+"} {}\n")
for n in (10,16,20,24,40): T('nested eval bracket %d'%n,"puts "+"[eval {"*n+"set c [string le| abc]"+"}]"*n+"\n")
for n in (10,20,40,200): T('nested eval stmt %d'%n,"eval {"*n+"set c [string le| abc]"+"}"*n+"\n")
for n in (200,1000): T('many open idx exprs %d'%n,"proc p {} {\n"+"if {$x && $a([foo} {}\n"*n+"if {$a([string le|} {}\n}\n")
for n in (200,): T('many ok %d'%n,"proc p {} {\n"+"if {$x && $a([foo])} {}\n"*n+"if {$a([string le|])} {}\n}\n")
for n in (5000,20000): T('many vars $a([x] in bad expr %d'%n,"if {"+"$b(1) "*n+"$a([string le|} {}\n")
T('long str',"if {\""+"é"*200000+"\" eq $a([string le|} {}\n")
for i,s in enumerate(["if {é$a([string le|} {}\n","if {$a(\r[string le|} {}\n","if {$a([string le|\r} {}\n","if {\ufeff$a([string le|} {}\n","\ufeffif {$a([string le|} {}\n","if {$a([string é|} {}\n","if {$a([string le|é} {}\n","if {$::é::a([string le|} {}\n","if {$a([string le|\0} {}\n","if {$a(\\|} {}\n","if {$a([string le\\|} {}\n","if {$|} {}\n","if {$(|} {}\n","if {$([string le|} {}\n","if {$::([string le|} {}\n","if {😀$a([string le|\\} {}\n"]): T(repr(s),s)
