"""iRules with after, catch and nested scripts in a when. python3 p.py NEW OLD...
Truth for W210: tclsh8.4, the version of iRules, runs the events one after another with global variables (an iRule's variables belong to the connection), timers last.
A W210 on a program that never reads an unset variable is FALSE. Every other difference between NEW and OLD is counted by code."""
import subprocess,sys,itertools,re,collections,tempfile,pathlib,os
W={'plain':'BODY','after':'after 9 { BODY }','aftere':'after 9 -periodic { BODY }','catch':'catch { BODY }','catchr':'catch { BODY } err','c_after':'catch { after 9 { BODY } }','after_c':'after 9 { catch { BODY } }','if':'if { [HTTP::uri] eq "/" } { BODY }','if_after':'if { 1 } { after 9 { BODY } }','after_if':'after 9 { if { 1 } { BODY } }','sw':'switch [HTTP::uri] { "/" { BODY } default { BODY } }','sw_after':'switch [HTTP::uri] { "/" { after 9 { BODY } } }','fe':'foreach q {1 2} { BODY }','after_fe':'after 9 { foreach q {1 2} { BODY } }','eval':'eval { BODY }','after_after':'after 9 { after 9 { BODY } }','id':'set id [after 9 { BODY }]','cc':'if { [catch { BODY } m] } { log local0. $m }','info':'if { [info exists v] } { after 9 { BODY } }','afterset':'after 9 { set v z; BODY }','incr':'foreach q {1} { catch { after 9 { append w $q; BODY } } }'}
R={'read':'log local0. $v','incr':'incr n; log local0. $n','two':'log local0. "$v $u"','unset':'unset v','info':'if { [info exists v] } { log local0. $v }'}
S={'before':(' set v a; set u 1; set n 1\n',''),'after':('',' set v b; set u 1; set n 1\n'),'both':(' set v a; set u 1; set n 1\n',' set v b\n'),'none':('',''),'cond':(' if { [HTTP::uri] ne "/" } { set v a; set u 1; set n 1 }\n',''),'event':(None,'')}
P={}
for (w,a),(r,b),(s,(x,y)) in itertools.product(W.items(),R.items(),S.items()):
    P[f'{w}-{r}-{s}']=('when CLIENT_ACCEPTED {\n set v a; set u 1; set n 1\n}\n' if x is None else '')+'when HTTP_REQUEST {\n'+(x or '')+' '+a.replace('BODY',b)+'\n'+y+'}\n'
d=pathlib.Path(tempfile.mkdtemp());H='''set ::bad 0
proc when {e b} {if {[catch {uplevel #0 $b} m]&&[string match "can't read*" $m]} {set ::bad 1}}
proc HTTP::uri {} {return /}
proc log {a b} {}
rename catch _c
proc catch {b args} {set r [uplevel 1 [list _c $b ::mm]]; if {[string match "can't read*" $::mm]} {set ::bad 1}; if {[llength $args]} {uplevel 1 [list set [lindex $args 0] $::mm]}; return $r}
rename when when0
proc when {e b} {if {[_c {uplevel #0 $b} m]&&[string match "can't read*" $m]} {set ::bad 1}}
rename after _a
proc after {t args} {_a 1 [lindex $args end]}
proc bgerror m {if {[string match "can't read*" $m]} {set ::bad 1}}
'''.replace('namespace','namespace')
H='namespace eval HTTP {}\n'+H
T={}
def tc(k):
    f=d/(k+'.tcl');f.write_text(H+P[k]+'_a 30 {set ::done 1}\nvwait ::done\nputs $::bad\n');q=subprocess.run(['/tmp/steward/bin/tclsh8.4',str(f)],capture_output=True,text=True);assert q.returncode==0,(k,q.stderr);return k,q.stdout.strip()=='1'
from concurrent.futures import ThreadPoolExecutor
with ThreadPoolExecutor(3) as e:T=dict(e.map(tc,P))
for k,t in P.items():(d/(k+'.irule')).write_text(t)
D={}
for b in sys.argv[1:]:
    o=subprocess.run([os.environ.get('BIN','/home/user/bin')+'/tcl-'+b,'diag','--dialect','f5-irules',*[str(d/(k+'.irule')) for k in P]],capture_output=True,text=True).stdout
    D[b]=collections.defaultdict(set)
    for m in re.finditer(r'(?m)^\S+/([^/]+)\.irule:(\d+):(\d+): (\w+ +[A-Z]+\d+ +.*)$',o):D[b][m[1]].add((int(m[2]),int(m[3]),m[4]))
    w={k for k in P if any('W210' in x[2] for x in D[b][k])}
    print(b,len(P),'programs, really read unset',sum(T.values()),'| W210 on',len(w),'true',sum(T[k] for k in w),'FALSE',sum(not T[k] for k in w),dict(collections.Counter(k.split('-')[0]+'-'+k.split('-')[2] for k in w if not T[k]).most_common(30)))
n=sys.argv[1]
for o in sys.argv[2:]:
    c=collections.Counter();ex={}
    for k in P:
        for s,z in(('ADDED',D[n][k]-D[o][k]),('REMOVED',D[o][k]-D[n][k])):
            for x in z:q=(s,x[2].split()[1],'really unset' if T[k] else 'never unset');c[q]+=1;ex.setdefault(q,[]).append(k)
    print('==',n,'against',o)
    for q,v in sorted(c.items()):print('  ',v,*q,sorted(set(ex[q]))[:6])
if os.environ.get('WHO'):
    F={b:{k for k in P if not T[k] and any('W210' in x[2] for x in D[b][k])} for b in D};print('programs with a false W210 by build:')
    for k in P:
        r=[k in F[b] for b in D]
        if any(r) and not all(r):print('  ',k,*['yes' if x else '-' for x in r])
    print('order',*D)
