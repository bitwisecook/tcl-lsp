# TclVM: words of substitutions, escapes and blanks, in nested commands; tclvm against tclsh
import subprocess,sys,os,itertools
from concurrent.futures import ThreadPoolExecutor
S='/Users/jimd/src/tcl-lsp-steward/bin/tclvm-'
V=os.environ.get('V','8.6');TS=f'/usr/local/bin/tclsh{V}'
A={'arr':'$a(x y)','brn':'${o p}','arb':'$a(${o p})','arc':'$a([id k])','arv':'$a($i)','cs':'[id q]','csb':'[id {}]','dlq':'$','dls':'$\\{','dle':'$\\"','esp':'\\ ','tab':'\\t','txt':'b','brk':'\\[','arn':'$a($c(z))','sub':'[id $a(x y)]','sq':'$::g'}
W={}
for x,y in itertools.product(A,A):W[f'{x}+{y}']=A[x]+A[y]
for x in A: W[x]=A[x]; W[f'q-{x}']='"m '+A[x]+' n"'; W[f'tr-{x}']='[id q]'+A[x]+'z'; W[f'dq-{x}']='x'+A[x]+'"'
C={'nest':'puts [cnt %s y]','nest2':'puts [cnt u [id %s] v]','top':'puts [catch {cnt %s y} m]:$m','set':'set r [id %s]; puts $r','app':'set r {}; lappend r %s; puts $r','ret':'return [cnt %s end]','fix':'puts [two w %s]','len':'puts [string length [string trim %s]]','li':'puts [lindex [list %s 2] 0]','if':'if {[cnt %s] eq "1:zz"} {puts eq} else {puts ne}','sw':'switch -- %s {b {puts B} v {puts V} default {puts D}}'}
PRE='''proc id x {return $x}
proc cnt args {return [llength $args]:$args}
proc two {p q} {return <$p|$q>}
set g G
proc t {} {
array set a {{x y} 1 v av k ak i ai cz acz}; array set c {z cz}; set {o p} v; set i v
%s
}
puts [catch t m]:$m
'''
P={f'{w}.{c}':PRE%(y%x) for (w,x),(c,y) in itertools.product(W.items(),C.items())}
E={'x':'$a(x$i)','c':'$a([id v])','n':'$a($c(z))','s':'$a(x y)','b':'$a(${o p})','miss':'$a(q$i)','u':'$zz($i)'}
EC={'expr':'set e {%s + 1}; puts [expr $e]','if':'set e {%s > 1}; if $e {puts T} else {puts F}','wh':'set n 0; set e {$n < %s}; while $e {incr n; if {$n>5} break}; puts $n','lit':'puts [expr {%s + 1}]','sw':'switch -- %s {x {return x} default {return dflt}}','swg':'switch -glob -- %s {4* {return x} default {return dflt}}','br':'set r {}; lappend r x[if 1 {return -code break %s}]y; puts late','ct':'set r {}; lappend r x[if 1 {return -code continue %s}]y; puts late','rt':'set r a[return %s]b; puts late','er':'set r {}; append r x[error %s]y; puts late'}
for (x,y),(c,z) in itertools.product(E.items(),EC.items()):
    P[f'E{x}.{c}']='proc id x {return $x}\nproc t {} {array set a {x1 5 v 41 cz 7 {x y} 3}; array set c {z cz}; set {o p} v; set i 1\n'+(z%y)+'\n}\nputs [catch t m]:$m\n'
def run(c,f):
    try:r=subprocess.run(c+[f],capture_output=True,text=True,timeout=20)
    except subprocess.TimeoutExpired:return 'timeout'
    return r.returncode!=0,r.stdout
def f(a):
    k,s,b=a;p='t/%s-%s-%s.tcl'%(V,b,k.replace('+','_'));open(p,'w').write(s);w=run([TS],p);g=run([S+b,'--tcl-version',V],p)
    return k,('ok' if g==w else 'BAD'),(w,g)
if __name__=='__main__':
    part,b=sys.argv[1],sys.argv[2];i,n=map(int,part.split('/'))
    I=[(k,s,b) for j,(k,s) in enumerate(P.items()) if j%n==i]
    with ThreadPoolExecutor(8) as e:R=list(e.map(f,I))
    bad=[r for r in R if r[1]=='BAD'];open(f'out-{V}-{b}-{i}of{n}','w').write('\n'.join(map(str,bad)))
    print(V,b,part,'of',len(P),':',len(R),'wrong',len(bad))
