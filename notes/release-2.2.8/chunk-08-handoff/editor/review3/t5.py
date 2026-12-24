import sys; sys.path.insert(0,'/tmp/claude-0/s/409314351984/scratchpad/review3')
from lsp import *
def T(n,src):
    c=L(sys.argv[1]); r,dt=comp(c,src,t=20); print(n,r,round(dt,2),'alive',c.p.poll(),flush=True); c.p.kill()
for n in (100,300,1000,2000):
    T('or open %d'%n,"if {"+"$x || "*n+"$a([string le|} {}\n"); T('or closed %d'%n,"if {"+"$x || "*n+"$a([string le|])} {}\n")
for n in (50,200,1000): T('nested idx $a( %d'%n,"if {"+"$a("*n+"[string le|} {}\n")
for n in (50,300): T('paren %d'%n,"if {"+"("*n+"$a([string le|} {}\n")
