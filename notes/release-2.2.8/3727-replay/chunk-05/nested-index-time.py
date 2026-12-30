import sys,time,tempfile
sys.path.insert(0,'/tmp/steward/run/wlsp')
from lsp import S
for n in (5000,10000,20000):
  for b in ('fin','final','5a7'):
    s=S(b,tempfile.mkdtemp());t=time.time();s.open('a.tcl','puts '+'$a('*n+'x'+')'*n+'\n');ok=s.settle('a.tcl',60);print(n,b,ok,s.dead,round(time.time()-t,1),flush=True);s.close()
