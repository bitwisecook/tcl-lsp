# br.py BUILD...: W210 on what scan, binary scan and regexp set inside one bracket. Truth: the program with values that match, in tclsh 8.6 (error = really unset)
import subprocess,sys,re,os,tempfile,itertools
from concurrent.futures import ThreadPoolExecutor as T
B='/tmp/steward-sets/bin/';D=tempfile.mkdtemp(prefix='steward-br')
W={'scan':'scan $c %c r','bscan':'binary scan $c a r','regexp':'regexp {(.)} $c -> r','regexpi':'regexp -nocase {(.)(.)?} $c m r','if':'if {$c ne {}} {scan $c %c r}','none':'string length $c','other':'scan $c %c q','unset':'scan $c %c r; unset r','catch':'catch {scan $c %c r}','catch2':'catch {error x}; scan $c %c r','eval':'eval {scan $c %c r}','nested':'string length [scan $c %c r]','two':'scan $c %c q; scan $c %c r','cond':'if {[scan $c %c r] == 1} {}','err':'catch {error x; scan $c %c r}','loop':'foreach i {} {scan $c %c r}'}
R={'set':'set r','dollar':'format %s $r','expr':'expr {$r eq 1}','ifb':'if 1 {set r}','incr':'string length "<$r>"','ex':'info exists r'}
C={'br':'puts [{W}; {R}]','ret':'return [{W}; {R}]','quoted':'puts "a [{W}; {R}] b"','str':'puts [string length [{W}; {R}]]','word':'puts "[{W}] $r"','list':'puts [list [{W}] $r]','before':'puts [list $r [{W}]]','stmt':'{W}; puts [{R}]','lines':'puts [\n  {W}\n  {R}\n ]','cond':'if {[{W}; {R}] ne {}} {puts y}','expr':'puts [expr {[string length [{W}]] + [string length $r]}]','set':'set z [{W}; {R}]; puts $z$r','catch':'puts [catch {{W}; {R}} m]$m','braces':'puts {[{W}; {R}]}','after':'puts [{W}]; puts $r'}
J=[]
for (w,a),(r,b),(k,c) in itertools.product(W.items(),R.items(),C.items()):
    if '{R}' not in c and r!='set':continue
    for p in ('proc','top'):
        s=c.replace('{W}',a).replace('{R}',b)
        if p=='top' and k=='ret':continue
        t='proc p {c} {\n %s\n}\np ab\n'%s if p=='proc' else 'set c ab\n%s\n'%s
        J.append((f'{w}.{r}.{k}.{p}',t))
def one(j):
    n,t=j;f=f'{D}/{n}.tcl';open(f,'w').write(t);p=subprocess.run([B+'tclsh8.6',f],capture_output=True,text=True)
    return n,'can\'t read "r"' in p.stderr+p.stdout,[len(re.findall(r"W210 +Variable 'r'",subprocess.run([B+'tcl-'+b,'diag','--dialect','tcl8.6',f],capture_output=True,text=True).stdout))>0 for b in sys.argv[1:]]
Q=list(T(6).map(one,J));print(len(Q),'programs, truly unset',sum(q[1] for q in Q))
for i,b in enumerate(sys.argv[1:]):
    F=[q[0] for q in Q if q[2][i] and not q[1]];M=[q[0] for q in Q if q[1] and not q[2][i]]
    print(b,'false',len(F),'missed',len(M));
    if i==0 or '-v' in os.environ.get('Q',''):
        for n,L in (('false',F),('missed',M)):
            c={}
            for x in L:c.setdefault(tuple(x.split('.')[::2]),[]).append(x)
            print('  ',n,{'.'.join(k):len(v) for k,v in c.items()})
for i,b in enumerate(sys.argv[2:],1):print('missed by',sys.argv[1],'not by',b,[q[0] for q in Q if q[1] and not q[2][0] and q[2][i]][:40])
for i,b in enumerate(sys.argv[2:],1):print('false in',sys.argv[1],'not in',b,[q[0] for q in Q if not q[1] and q[2][0] and not q[2][i] and q[0].split('.')[2] not in ('word','list','expr') and q[0][:3]!='if.'][:40])
