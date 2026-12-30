# p.py V bins...: text run as an expression or script reads/writes a local or a global; original against tcl opt / minify
import subprocess,sys,itertools,collections,os
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:]
# evaluators of text in $c, giving a printable value
EV={'expr':'puts [expr $c]','expr2':'puts [expr $c + 1]','expr3':'puts [expr 1 + $c * 2]','if':'if $c {puts y} else {puts n}','elif':'if {0} {} elseif $c {puts y}','while':'set k 0; while $c {puts w; if {[incr k]>2} break}','whb':'puts [while $c {break}]','for':'for {set k 0} $c {incr k} {puts f; if {$k>1} break}','eval':'eval "puts \\[expr {$c}\\]"','uplev':'puts [uplevel 0 [list expr $c]]','catch':'catch {expr $c} r; puts $r','ret':'set z [expr $c]; puts $z','time':'time {puts [expr $c]} 1','dq':'puts [expr "$c"]','tern':'puts [expr {1 ? [expr $c] : 0}]','inr':'incr z [expr $c]; puts $z','fe':'foreach q {1 2} {puts [expr $c]}','sw':'switch -- [expr $c] {1 {puts one} default {puts d}}','up0':'uplevel #0 {puts [expr $::c]}','sub':'puts [subst "\\[expr {$c}\\]"]'}
TX={'rd':'$n > 2','rdb':'${n} > 2','cmd':'[set n] > 2','wr':'[incr n] < 9','wr2':'[set n 7] == 7','app':'[string length [append n 1]] > 1','gl':'$::n > 2','num':'4','un':'[unset n; set n 3] > 1','m':'$m + $n'}
SH={ # how c gets its text, and where n lives
'lit':lambda e,t:'proc p {} {set n 5; set m 2; set ::n 6; set c {%s}; %s; puts [catch {set n} x]$x; set n 8; puts $n$m}\np\nputs $::n\n'%(t,e),
'arg':lambda e,t:'proc p {c} {set n 5; set m 2; set ::n 6; %s; set n 8; puts $n; set m 3; puts $m}\np {%s}\nputs $::n\n'%(e,t),
'top':lambda e,t:'set n 5; set m 2\nset c {%s}\n%s\nset n 8; set m 4\nputs $n$m\n'%(t,e),
'gp':lambda e,t:'proc q {c} {global n m; %s}\nset n 5; set m 2\nq {%s}\nset n 8; set m 4\nputs $n$m\n'%(e,t),
'gq':lambda e,t:'proc q {c} {%s}\nset n 5; set m 2\nq {%s}\nset n 8; set m 4\nputs $n$m\n'%(e,t.replace('$n','$::n').replace('${n}','${::n}').replace('$m','$::m').replace(' n',' ::n').replace('$::::','$::')),
'nest':lambda e,t:'proc a {c} {%s}\nproc q {c} {a $c}\nset n 5; set m 2\nq {%s}\nset n 8; set m 4\nputs $n$m\n'%(e,t.replace('$n','$::n').replace('${n}','${::n}').replace('$m','$::m').replace(' n',' ::n').replace('$::::','$::')),
'brn':lambda e,t:'proc p {c f} {set n 5; set m 2; if {$f} {%s} else {puts $n}; set n 8; puts $n$m}\np {%s} 1\np {%s} 0\n'%(e,t,t),
'snk':lambda e,t:'proc p {c f} {set m 2; set n 5; if $c {puts $n}; if {$f} {%s; puts $n}; puts $m}\np {%s} 1\np {%s} 0\n'%(e,t,t),
'loop':lambda e,t:'proc p {c} {set m 1; foreach n {1 5 9} {%s}; set n 0; puts $n$m}\np {%s}\n'%(e,t),
}
P={f'{e}.{t}.{s}':SH[s](EV[e],TX[t]) for e in EV for t in TX for s in SH}
os.makedirs('t',exist_ok=True);K=sorted(P)
def run(f):
    try:r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=10,stdin=subprocess.DEVNULL);return r.returncode,r.stdout,r.stderr.split('\n')[0] if r.returncode else ''
    except subprocess.TimeoutExpired:return 'T','',''
def one(k):
    f=f't/{V}.{k}.tcl';open(f,'w').write(P[k]);o=run(f);R={}
    for b in B:
        for a,c in (('o',['opt','--profile','full']),('m',['minify','--aggressive'])):
            x=subprocess.run(['../../bin/tcl-'+b,*c,'--dialect','tcl'+V,f],capture_output=True,text=True).stdout
            g=f't/{V}.{k}.{b}.{a}.tcl';open(g,'w').write(x);n=run(g);R[b,a]=(n[:2]==o[:2],a=='o' and x.strip()!=P[k].strip(),n)
    return k,o,R
with ThreadPoolExecutor(8) as ex:X=list(ex.map(one,K))
print(V,len(K),'original fails',sum(o[0]!=0 for k,o,R in X))
for b in B:
  for a in 'om':
    w=[k for k,o,R in X if o[0]==0 and not R[b,a][0]]
    print(b,a,'wrong',len(w),'changed',sum(R[b,a][1] for k,o,R in X),*[dict(collections.Counter(k.split('.')[i] for k in w)) for i in range(3)],w[:4])
b=B[0]
for o_ in B[1:]:
  for a in 'om':
    w=[k for k,o,R in X if o[0]==0 and not R[b,a][0] and R[o_,a][0]];print('NEW wrong vs',o_,a,len(w),w[:12])
