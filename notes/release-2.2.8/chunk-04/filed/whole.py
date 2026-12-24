import sys,re
seed0=int(sys.argv[1]);sys.argv=['x','0','0']
import gen3,gen2
H='interp recursionlimit {} 200\n'
def go(seed):
    r=['8.6','9.0','9.1'][seed%3];P,C=gen3.omk(seed)
    def bad(pi,ci):
        s=H+''.join(P[i] for i in pi)+''.join(C[i] for i in ci);A=gen2.sh(r,s);oo=gen2.opt(gen2.NEW,r,s);B=gen2.sh(r,oo);return A!=B,s,oo,A,B
    pi=list(range(len(P)));lo,hi=0,len(C)
    if not bad(pi,range(hi))[0]:print('clean');return
    while hi-lo>1:
        m=(lo+hi)//2
        if bad(pi,range(m))[0]:hi=m
        else:lo=m
    ci=list(range(hi))
    if bad(pi,[hi-1])[0]:ci=[hi-1]
    n=max(1,len(pi)//2)
    while n:
        i=0
        while i<len(pi):
            q=pi[:i]+pi[i+n:]
            if q and bad(q,ci)[0]:pi=q
            else:i+=n
        n//=2
    x=bad(pi,ci);print(r,len(pi),'procs',len(ci),'calls');print(x[1][-2600:]);print('OUT',x[2][-3000:]);print('T',str(x[3])[-200:]);print('X',str(x[4])[-200:])
go(seed0)
