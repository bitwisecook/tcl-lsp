import sys; sys.path.insert(0,'/tmp/claude-0/s/409314351984/scratchpad/review3')
from lsp import *
def T(n,src,lang='tcl'):
    c=L(sys.argv[1]); r,dt=comp(c,src,lang,t=9); print(n,r,round(dt,2),'alive',c.p.poll(),flush=True); c.p.kill()
for n in (8,30,100):
    T('nested [expr {$a( %d'%n,"if {"+"$a([expr {"*n+"$a([string le|"+"}"*n+"} {}\n")
    T('nested [expr {$x||[expr %d'%n,"if {"+"$x || [expr {"*n+"$a([string le|"+"}]"*n+"} {}\n")
for n in (8,16,24,60): T('eval bracket %d'%n,"puts "+"[eval {"*n+"set c [string le| abc]"+"}]"*n+"\n")
for n in (8,16,60): T('eval stmt %d'%n,"eval {"*n+"set c [string le| abc]"+"}"*n+"\n")
for n in (100,400): T('many open idx %d'%n,"proc p {} {\n"+"if {$x && $a([foo} {}\n"*n+"if {$a([string le|} {}\n}\n")
for n in (5000,): T('bad expr long %d'%n,"if {"+"$b(1) "*n+"$a([string le|} {}\n")
for n in (200,2000): T('mult %d'%n,"if {"+"$b(1) + "*n+"$a([string le|} {}\n")
T('long str',"if {\""+"é"*100000+"\" eq $a([string le|} {}\n")
for s in ["if {é$a([string le|} {}\n","if {$a(\r[string le|} {}\n","if {$a([string le|\r} {}\n","if {\ufeff$a([string le|} {}\n","\ufeffif {$a([string le|} {}\n","if {$a([string é|} {}\n","if {$a([string le|é} {}\n","if {$::é::a([string le|} {}\n","if {$::n::a([string le|} {}\n","if {$a([string le|\0} {}\n","if {$a(\\|} {}\n","if {$a([string le\\|} {}\n","if {$|} {}\n","if {$(|} {}\n","if {$([string le|} {}\n","if {$::([string le|} {}\n","if {😀$a([string le|\\} {}\n"]: T(repr(s),s)
