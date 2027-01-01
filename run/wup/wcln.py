"""wcln: a test that clears b with a helper, sets it, and reads it later (body to -cleanup, next test, catch). python3 wcln.py 8.6 NEW OLD..."""
import sys,re,subprocess,itertools,os,collections
V,*B=sys.argv[1:];D='/tmp/r/wcln';os.makedirs(D,exist_ok=True)
H='proc drop {} {unset -nocomplain ::b}\nproc mk {} {return 5}\n'
U={'drop':'drop','dropcat':'catch {drop}','un':'unset -nocomplain b','two':'drop; drop','unc':'catch {unset b}','if':'if {$c} {drop}'}
W={'set':'set b 2','mk':'set b [mk]','set2':'set x 1; set b $x','app':'append b x','lap':'lappend b x','inc':'incr b','arr':'foreach b {1 2} {}','ex':'set b 2; expr {1+1}','rd':'set b 2; puts $b','tr':'set b 2; mk'}
R={'plain':'puts $b','g':'if {[info exists b]} {puts $b}','gp':'if {[info exists b]} {puts $b}\n puts $b','gu':'if {[info exists b]} {unset b}','pu':'puts $b; unset b','u':'unset b','ng':'if {![info exists b]} {puts n}\n puts $b','nx':'if {![info exists b]} {return}\n puts $b','gz':'if {[info exists z]} {puts $z}\n puts $b','v':'if {[llength [info vars b]]} {puts x}\n puts $b','e':'set e [info exists b]\n puts $b','cat':'catch {set b}\n puts $b','if':'if {$b eq {}} {puts e}\n puts $b','drop2':'puts $b; drop','mkp':'mk; puts $b'}
T='package require tcltest\n'
PL={'bc':T+'tcltest::test a {{}} -body {{\n {u}\n {w}\n}} -cleanup {{\n {r}\n}}','sb':T+'tcltest::test a {{}} -setup {{\n {u}\n {w}\n}} -body {{\n {r}\n}}','sc':T+'tcltest::test a {{}} -setup {{\n {u}\n {w}\n}} -body {{mk}} -cleanup {{\n {r}\n}}','sbc':T+'tcltest::test a {{}} -setup {{\n {u}\n}} -body {{\n {w}\n}} -cleanup {{\n {r}\n}}','bb':T+'tcltest::test a {{}} -body {{\n {u}\n {w}\n {r}\n}}','tt':T+'tcltest::test a {{}} -body {{\n {u}\n {w}\n}}\ntcltest::test b {{}} -body {{\n {r}\n}}','ot':T+'{u}\ntcltest::test a {{}} -body {{\n {w}\n}} -cleanup {{\n {r}\n}}','top':'{u}\n{w}\n{r}','catch':'catch {{\n {u}\n {w}\n}}\n{r}','try':'try {{\n {u}\n {w}\n}} finally {{\n {r}\n}}'}
if os.environ.get('SM'):
    U={k:U[k] for k in('drop','un')};W={k:W[k] for k in('set','mk','app','lap','rd','tr')}
S={f'{p}.{u}.{w}.{r}':H+PL[p].format(u=U[u],w=W[w],r=R[r])+'\n' for p,u,w,r in itertools.product(PL,U,W,R)};K=sorted(S)
for k in K:open(f'{D}/{k}.tcl','w').write(S[k])
open(D+'/drv','w').write(open('/tmp/r/wgrd8.6/drv').read());T={};G={}
for i in range(0,len(K),400):
    o=subprocess.run(['/tmp/steward/bin/tclsh'+V,D+'/drv',D]+K[i:i+400],capture_output=True,text=True);assert o.returncode==0,o.stderr
    for l in o.stdout.splitlines():
        k,r=l.split(' ',1);T[k]='error' if 'E' in r else 'true' if 'N' not in r else 'some' if 'T' in r else 'never'
for b in B:
    G[b]=set()
    for i in range(0,len(K),300):
        o=subprocess.run([f'/home/user/bin/tcl-{b}','diag','--dialect','tcl'+V]+[f'{D}/{k}.tcl' for k in K[i:i+300]],capture_output=True,text=True);assert 'diagnostics=' in o.stderr
        G[b]|=set(re.findall(r"/([\w.-]+)\.tcl:\d+:\d+: \w+ +W210 +Variable '(?:::)?b'",o.stdout))
print(V,len(K),collections.Counter(T.values()))
for b in B:print(b,{t:sum(T[k]==t and k in G[b] for k in K) for t in('true','some','never','error')})
n=B[0]
for o in B[1:]:
    for t,a,b,w in(('true',G[o],G[n],'LOST'),('some',G[o],G[n],'LOST'),('true',G[n],G[o],'GAINED'),('never',G[n],G[o],'NEW FALSE'),('never',G[o],G[n],'FALSE GONE')):
        x=[k for k in K if T[k]==t and k in a-b];c=[dict(collections.Counter(k.split('.')[i] for k in x)) for i in range(4)]
        print(f'{n} against {o}: {t} {w} {len(x)}',*c,x[:4])
