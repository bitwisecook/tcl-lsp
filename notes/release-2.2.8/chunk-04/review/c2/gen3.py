import os
# gen2 plus uplevel passthroughs, try with handlers that bind, and links
import sys,random
import gen2
o=gen2.stmt
def stmt(R,d,loop,ind):
    k=R.random()
    if d<=3:
        b=lambda l=False:gen2.body(R,d,l,ind)
        if k<.07:return 'rep '+b()
        if k<.10:return 'u%d'%R.randint(0,2)
        if k<.17:
            s='try '+b(loop)
            s+=R.choice([' on ok {r} {puts r=$r}',' on ok r - on error {e} {puts he}',' on ok {r o} {set a $r}',' on error {e} '+b(loop),' on return {r} {puts ret$r}',''])
            if R.random()<.4 or s.endswith('}')and ' on ' not in s:s+=' finally '+b()
            return s
        if k<.20:return 'set %s [%s]'%(R.choice(gen2.V),o(R,9,loop,ind))
        if k<.22:return 'puts [if {%s} %s else %s]'%(gen2.cond(R),b(),b())
        if k<.24:return R.choice(['return 7','puts [catch {return 4} b]$b','lmap a {1 2} %s'%b(True),'dict for {a b} {1 2} %s'%b(True)])
    return o(R,d,loop,ind)
gen2.stmt=stmt
omk=gen2.mk
PRE='proc rep {b} {uplevel 1 $b}\nproc u0 {} {uplevel 1 {set a [expr {$p+1}]}}\nproc u1 {} {uplevel 1 {if {$p > 0} {puts big} else {puts small}}}\nproc u2 {} {uplevel 1 {incr b; set c $b}}\n'
def proc(R,i):
    return PRE*(1)+op(R,i)
op=gen2.proc
gen2.proc=proc
def job(seed):
    r=['8.6','9.0','9.1'][seed%3]
    P,C=omk(seed);res=[]
    s='interp recursionlimit {} 200\n'+''.join(P)+''.join(C)
    A=gen2.sh(r,s);oo=gen2.opt(gen2.NEW,r,s);B=gen2.sh(r,oo)
    if A==B:return seed,r,'ok',[]
    for i in range(len(P)):
        q='interp recursionlimit {} 200\n'+P[i]+''.join(C[3*i:3*i+3])
        A=gen2.sh(r,q);oo=gen2.opt(gen2.NEW,r,q);B=gen2.sh(r,oo)
        if A!=B and B[0]!='timeout' and 'nested eval' not in str(A):res.append((q,oo,A,B,gen2.sh(r,gen2.opt(gen2.BASE,r,q))==A))
    return seed,r,'bad',res
gen2.job=job
src=open('gen2.py').read().split("if __name__=='__main__':")[1]
import time,concurrent.futures as cf
from gen2 import *
exec('if 1:'+src)
