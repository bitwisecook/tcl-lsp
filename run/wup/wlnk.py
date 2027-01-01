"""wlnk: a name linked to the global frame (or not), with and without unset, then a script that uplevel #0 runs, then a read. python3 wlnk.py 8.6 NEW OLD...
Each program runs with c = 0 and 1. true = the read always fails, some = for one value, never = it never does."""
import sys,re,subprocess,itertools,os,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];D=f'/tmp/r/wlnk{V}';os.makedirs(D,exist_ok=True)
LK={'none':('',None),'global':('global b','b'),'up0':('upvar #0 b b','b'),'upcfg':('upvar #0 cfg b','cfg'),'up0ns':('upvar #0 ::nn::v b','::nn::v'),'var':('variable b','::nn::b'),'nsup':('namespace upvar ::nn v b','::nn::v'),'globalz':('global z2','b')}
CL={'':'','un':'unset -nocomplain b','unb':'set b 0; unset b','cun':'catch {unset b}','ifun':'if {[info exists b]} {unset b}','condun':'if {$c} {unset -nocomplain b}','set':'set b 0'}
W={'c':'catch {%s}','cm':'if {[catch {%s} m]} {puts $m}','rc':'set rc [catch {%s} m]','plain':'%s','try':'try {%s} on error m {}','if':'if {$c} {catch {%s}}','fe':'foreach i {1 2} {catch {%s}}'}
def scr(g):return {'list':f'uplevel #0 [list set {g} 1]','brace':f'uplevel #0 {{set {g} 1}}','sv':('set s {set %s 1}'%g,'uplevel #0 $s'),'parm':'uplevel #0 $scr','quote':f'uplevel #0 "set {g} $c"','args':f'uplevel #0 set {g} 1','eval':f'uplevel #0 [list eval {{set {g} 1}}]','source':'uplevel #0 [list source $::f]','help':'uplevel #0 [list sb]','z':'uplevel #0 [list set zz 1]','zsv':('set s {set zz 1}','uplevel #0 $s'),'puts':'uplevel #0 [list puts x]','unset':f'uplevel #0 [list unset -nocomplain {g}]','ns':f'namespace eval :: [list set {g} 1]'}
P={}
for (l,(lk,g)),(c,cl),(w,wr) in itertools.product(LK.items(),CL.items(),W.items()):
    g=g or 'b'
    for s,x in scr(g).items():
        if (w in('if','fe','try','rc')) and s not in('list','brace','sv','z','parm'):continue
        p,x=x if isinstance(x,tuple) else ('',x)
        P[f'{l}.{c or "-"}.{w}.{s}']='proc sb {} {set ::%s 1}\nnamespace eval nn {variable v; variable b}\nset f [file join [file dirname [info script]] src-%s.txt]\nproc nn::p {c scr} {\n%s}\n'%(g,g.replace(':','_'),''.join(f'    {y}\n' for y in (lk,cl,p,wr%x,'puts "=$b"') if y))
        if s=='source':open(f"{D}/src-{g.replace(':','_')}.txt",'w').write(f'set {g} 1\n')
K=sorted(P)
for k in K:open(f'{D}/{k}.tcl','w').write(P[k]+'nn::p $C {set %s 1}\n'%(LK[k.split('.')[0]][1] or 'b'))
open(f'{D}/drv','w').write('''foreach f [lrange $argv 1 end] {
 set r {}
 foreach c {0 1} {set i [interp create]; interp eval $i [list set C $c]; interp eval $i {rename puts _p; proc puts args {}; set auto_noexec 1}
  lappend r [expr {[catch {interp eval $i [list source [lindex $argv 0]/$f.tcl]} m] ? ([string match {*"b": no such var*} $m] ? "T" : "E:$m") : "N"}]; interp delete $i}
 puts [list $f $r]
}''')
T={}
for i in range(0,len(K),300):
    o=subprocess.run(['/tmp/steward/bin/tclsh'+V,D+'/drv',D]+K[i:i+300],capture_output=True,text=True);assert o.returncode==0,o.stderr
    for l in o.stdout.splitlines():
        k,r=l.split(' ',1);T[k]='error' if 'E:' in r else 'true' if 'N' not in r else 'some' if 'T' in r else 'never'
G={}
def go(a):
    b,L=a;o=subprocess.run([f'/home/user/bin/tcl-{b}','diag','--dialect','tcl'+V]+[f'{D}/{k}.tcl' for k in L],capture_output=True,text=True);assert 'diagnostics=' in o.stderr
    return b,re.findall(r"/([\w.-]+)\.tcl:\d+:\d+: \w+ +W210 +Variable 'b'",o.stdout)
with ThreadPoolExecutor(3) as e:
    for b,l in e.map(go,[(b,K[i:i+200]) for b in B for i in range(0,len(K),200)]):G.setdefault(b,set()).update(l)
print(V,len(K),dict(collections.Counter(T.values())))
for b in B:print(b,{t:sum(T[k]==t and k in G[b] for k in K) for t in('true','some','never','error')})
n=B[0]
for o in B[1:]:
    for t,a,b,w in(('true',G[o],G[n],'LOST'),('some',G[o],G[n],'LOST'),('true',G[n],G[o],'GAINED'),('never',G[n],G[o],'NEW FALSE'),('never',G[o],G[n],'FALSE GONE')):
        x=[k for k in K if T[k]==t and k in a-b];c=[dict(collections.Counter(k.split('.')[i] for k in x).most_common(9)) for i in range(4)]
        print(f'{n} against {o}: {t} {w} {len(x)}',*c,x[:int(os.environ.get('SHOW',6))] if w!='GAINED' else '')
