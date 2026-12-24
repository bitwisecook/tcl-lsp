from drv import *
import time
for name,mk in [('procs',lambda n:''.join('proc p%d {a b} {\n  if {$a > %d} { set x [string length $b]; rename foo%d bar%d }\n  return [list proc q%d $x]\n}\n'%(i,i,i,i,i) for i in range(n))),('long',lambda n:'set d {'+'proc rename interp namespace '*(n*5)+'}\n')]:
  for n in (500,2000):
    t=mk(n)+'set c [string le abc]\n'
    r=[]
    for b in ('../srv-rust','./srvB'):
        s=S(b);comp(s,'set c [string le abc]\n');t0=time.time();x=comp(s,t);r.append((x,round(time.time()-t0,2)));s.kill()
    print(name,n,len(t),r)
