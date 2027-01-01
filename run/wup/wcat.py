"""wcat: reads inside `catch`/`try` and looks in brackets after a helper that unsets (guard file 22). python3 wcat.py 8.6 NEW OLD..."""
import sys,re,subprocess,itertools,os,collections
V,*B=sys.argv[1:];D='/tmp/r/wcat';os.makedirs(D,exist_ok=True)
H='proc drop {} {unset -nocomplain ::b}\nproc dropt {} {drop}\nproc id x {return $x}\nproc setb {} {set ::b 1}\n'
U={'drop':'drop','dropset':'set b 1; drop','un':'unset -nocomplain b','two':'dropt','cat':'catch {drop}'}
R={'cs':'catch {set b}','csv':'catch {set b} v; puts $v','cp':'catch {puts $b}','cpv':'catch {puts $b} v; puts $v','cpa':'catch {puts $b}; puts $b','csa':'catch {set b}; puts $b','css':'catch {set b 1}; puts $b','c2':'catch {set x 1; puts $b}','try':'try {puts $b} on error m {puts $m}','trya':'try {set b} on error m {set b 1}; puts $b','if':'if {[catch {set b}]} {set b 0}; puts $b','ifn':'if {![catch {set b}]} {puts $b}','ifw':'if {[catch {set b}]} {puts $b}','ife':'if {[catch {set b} v]} {puts $b} else {puts $v}','br':'puts [id b]; puts $b','brs':'set e [info exists b]; puts $b','brl':'puts [string length $b]','bri':'puts [id $b]','brq':'puts "[id b] $b"','lst':'set l [list a b c]; puts $b','lstq':'puts [list b $b]','str':'puts [string cat b]; puts $b','setb':'setb; puts $b','brset':'id [setb]; puts $b','bset':'puts [set b]','bset2':'set x [set b]; puts $x','binc':'puts [incr b]; puts $b','bapp':'puts [append b x]; puts $b','elif':'if {$c} {puts [info exists b]} else {puts $b}; puts x','lp':'foreach b2 [list b c] {puts $b}','cmt':'set t [clock seconds]; puts $b'}
PL={'top':'{b}','tst':'package require tcltest\ntcltest::test a {{}} -body {{\n{b}\n}}','set':'package require tcltest\ntcltest::test a {{}} -setup {{{u}}} -body {{\n{r}\n}}','ns':'namespace eval q {{variable b}}\n{b}','proc':'proc p {{c}} {{\n global b\n{b}\n}}\np $c'}
S={f'{p}.{u}.{r}':H+PL[p].format(b=U[u]+'\n'+R[r],u=U[u],r=R[r])+'\n' for p,u,r in itertools.product(PL,U,R)};K=sorted(S)
for k in K:open(f'{D}/{k}.tcl','w').write(S[k])
T={};drv=open('/tmp/r/wgrd8.6/drv').read();open(D+'/drv','w').write(drv)
o=subprocess.run(['/tmp/steward/bin/tclsh'+V,D+'/drv',D]+K,capture_output=True,text=True);assert o.returncode==0,o.stderr
for l in o.stdout.splitlines():
    k,r=l.split(' ',1);T[k]='error' if 'E' in r else 'true' if 'N' not in r else 'some' if 'T' in r else 'never'
G={}
for b in B:
    G[b]=set()
    for i in range(0,len(K),200):
        o=subprocess.run([f'/home/user/bin/tcl-{b}','diag','--dialect','tcl'+V]+[f'{D}/{k}.tcl' for k in K[i:i+200]],capture_output=True,text=True);assert 'diagnostics=' in o.stderr
        G[b]|=set(re.findall(r"/([\w.-]+)\.tcl:\d+:\d+: \w+ +W210 +Variable '(?:::)?b'",o.stdout))
print(V,len(K),collections.Counter(T.values()))
for b in B:print(b,{t:sum(T[k]==t and k in G[b] for k in K) for t in('true','some','never','error')})
n=B[0]
for o in B[1:]:
    for t,a,b,w in(('true',G[o],G[n],'LOST'),('some',G[o],G[n],'LOST'),('true',G[n],G[o],'GAINED'),('never',G[n],G[o],'NEW FALSE'),('never',G[o],G[n],'FALSE GONE')):
        x=[k for k in K if T[k]==t and k in a-b];c=[dict(collections.Counter(k.split('.')[i] for k in x)) for i in range(3)]
        print(f'{n} against {o}: {t} {w} {len(x)}',*c)
