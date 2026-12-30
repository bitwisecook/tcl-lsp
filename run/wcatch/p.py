# p.py V new old...: a global written by a script in the global frame, or by its full name in a namespace, with a `catch` around it or not, and with a command before, in or after the write that can fail or not; W210 of $a against tclsh's "no such variable"
import sys,subprocess,os,re,collections,itertools
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];v=float(V);os.makedirs('t',exist_ok=True)
# %s is the write's name: `a` where the script runs in the global namespace, `::a` in q
S={'w':'set %s 1','nw':'','fw':'open /no/such; set %s 1','ew':'error e; set %s 1','pw':'puts hi; set %s 1','vw':'set zz 1; set %s 1','lw':'llength {1 2}; set %s 1','wf':'set %s 1; open /no/such','bf':'set %s [open /no/such]','bo':'set %s [llength {1 2}]','if':'if 1 {open /no/such; set %s 1}','iw':'if 1 {set %s 1}','cf':'catch {open /no/such}; set %s 1','cw':'open /no/such; catch {set %s 1}','wu':'set %s 1; unset %s','uw':'catch {unset %s}; set %s 1','sf':'source /no/such; set %s 1','uf':'nocmd; set %s 1','rf':'set zz $nosuch; set %s 1','ic':'incr %s','ap':'append %s 1','lf':'foreach i {1 2} {set %s 1}','le':'foreach i {} {set %s 1}','we':'set zz [catch {error e}]; set %s 1'}
N={'u0':('uplevel #0 {%s}','a'),'g':('namespace eval :: {%s}','a'),'q':('namespace eval q {%s}','::a'),'qu':('namespace eval q {uplevel #0 {%s}}','a'),'uq':('uplevel #0 {namespace eval q {%s}}','::a'),'e':('eval {%s}','a'),'i':('if 1 {%s}','a')}
if v>=8.5:N['ap']=('apply {{} {%s}}','::a')
C={'no':'%s','c':'catch {%s}','cm':'catch {%s} m','ic':'if {[catch {%s}]} {puts c}','sc':'set r [catch {%s}]','qc':'namespace eval r {catch {%s}}','uc':'uplevel #0 {catch {%s}}','cc':'catch {catch {%s}}','hc':'catch {puts hi; %s}','ch':'catch {%s; puts hi}'}
R={'p':'puts $a','h':'puts hi\nputs $a','u':'catch {unset a}\nputs $a'}
F={'top':'%s\n%s','tst':'package require tcltest\n::tcltest::test t d -body {\n%s\n%s\n} -result {}'}
P={}
for (f,t),(c,x),(n,(y,a)),(s,w),(r,z) in itertools.product(F.items(),C.items(),N.items(),S.items(),R.items()):
    if r!='p' and (f!='top' or c not in('no','c','ic')):continue
    P[f'{f}.{c}.{n}.{s}.{r}']=t%(x%(y%w.replace('%s',a)),z)+'\n'
i,n=map(int,os.environ.get('SHARE','1/1').split('/'));K=sorted(P)[i-1::n]
for k in K:open(f't/{V}.{k}.tcl','w').write(P[k])
def tc(k):
    r=subprocess.run(['tclsh'+V,f't/{V}.{k}.tcl'],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);o=r.stdout+r.stderr
    return k,'raises' if '"a": no such variable' in o else 'runs' if r.returncode==0 and '==== t' not in o else 'other'
with ThreadPoolExecutor(5) as e:T=dict(e.map(tc,K))
D={}
for b in B:
    D[b]=set()
    def go(L):
        r=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f't/{V}.{k}.tcl' for k in L],capture_output=True,text=True);assert 'diagnostics=' in r.stderr,r.stderr[:300];return r.stdout
    with ThreadPoolExecutor(4) as e:
        for o in e.map(go,[K[i:i+80] for i in range(0,len(K),80)]):D[b]|=set(re.findall(r"t/"+re.escape(V)+r"\.(\S+?)\.tcl:\d+:\d+: \w+ +W210 +Variable '(?:::)?a'",o))
g=lambda l:dict(collections.Counter('.'.join(k.split('.')[1:4]) for k in l).most_common(25))
print(V,len(K),dict(collections.Counter(T.values())))
for b in B:
    f=[k for k in K if T[k]=='runs' and k in D[b]];s=[k for k in K if T[k]=='raises' and k not in D[b]];print(b,'false',len(f),'silent',len(s),g(s) if os.environ.get('SHOW') else '')
n=B[0]
for o in B[1:]:
    for t in('raises','runs','other'):
        l=[k for k in K if T[k]==t and k in D[o]-D[n]];x=[k for k in K if T[k]==t and k in D[n]-D[o]]
        print('vs',o,t,'LOST',len(l),g(l),l[:12],'NEW',len(x),g(x),x[:12])
