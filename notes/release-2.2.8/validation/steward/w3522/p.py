# element writes with computed keys, array queries after them, results a handler variable receives; second part runs tclvm
import subprocess,sys,os
from concurrent.futures import ThreadPoolExecutor
S='/Users/jimd/src/tcl-lsp-steward/bin/';V=os.environ.get('V','8.6');v=float(V)
P={}
W={'inc':'incr a($i)','incs':'incr a($i) $i','fe':'foreach a($i) {5 6} {}','fe2':'foreach {q a($i)} {5 6} {}','cat':'catch {foo} a($i)','cato':'catch {foo} m','set':'set a($i) 1','sete':'set a([expr {$i+1}]) 1','app':'append a($i) x','lap':'lappend a($i) x','scan':'scan 12 %d a($i)','reg':'regexp {b} abc a($i)','regs':'regsub b abc c a($i)','as':'array set a [list $i 2]','asn':'array set a $i','mix':'set a(p$i,q) 1','quo':'set "a($i)" 1','nest':'set a($b($i)) 1','gets':'set a([string length $i]) 1','up':'upvar 0 a($i) z; set z 1','vw':'vwait_none a($i)','uns':'set a(1) 1; unset a($i)','lmap':'set z [lmap a($i) {1 2} {set i}]','las':'lassign {1 2} a($i) q','dset':'dict set a($i) k 1','binsc':'binary scan ab a a($i)','trr':'try {error x} on error a($i) {}','tro':'try {set q 1} on ok a($i) {}','cond':'if {[incr a($i)]} {}','wh':'while {[incr a($i)] < 3} {}','sub':'set r [set a($i) 4]','info':'info exists a($i)'}
R={'ae':'if {[array exists a]} {puts yes} else {puts no}','aez':'set z [array exists a]; if {$z} {puts yes} else {puts no}','sz':'if {[array size a] > 0} {puts yes} else {puts no}','ie':'if {[info exists a]} {puts yes} else {puts no}','ie1':'if {[info exists a(1)]} {puts yes} else {puts no}','nm':'if {[llength [array names a]]} {puts yes} else {puts no}','t':'puts [expr {[array exists a] ? "y" : "n"}]','ow':'set i 2; puts $i[lsort [array names a]]','ow2':'set i 2; return $i','use':'puts $i','dead':'return ok','and':'if {$i && [array exists a]} {puts yes} else {puts no}'}
for w,x in W.items():
  if v<8.6 and w in('lmap','trr','tro'): continue
  if v<8.5 and w in('las','dset'): continue
  for r,y in R.items():
    P[f'E.{w}.{r}.p']='array set b {1 7}\nproc p {} {global b; set i 1; '+x+'; '+y+'}\nputs [catch {p} m]$m\n'
    P[f'E.{w}.{r}.l']='array set b {1 7}\nproc p {} {global b; foreach n {1 2} {set i 1; '+x+'; '+y.replace('return','set k')+'}; return [array exists a]}\nputs [catch {p} m]$m\n'
    P[f'E.{w}.{r}.c']='array set b {1 7}\nproc p {f} {global b; set i 1; if {$f} {'+x+'}; '+y+'}\nputs [catch {p 1} m]$m\nputs [catch {p 0} m]$m\n'
if v>=8.6:
  B={'set':'set z 1','inc':'incr z','two':'puts a; set z 1','if':'if {$k} {set z 1} else {set z 2}','app':'append z q','sub':'set z [string length abc]','fe':'foreach z {1 2} {}','call':'g 3','lst':'set z 1; set y 2','ret':'return 5','cat':'catch {set z 1}','thr':'throw X msg','ev':'eval {set z 1}'}
  H={'ok':'on ok m {}','okb':'on ok m {set y 1}','oko':'on ok {m o} {}','okr':'on ok m {puts $m}','okd':'on ok m - on error m {}','ret':'on return m {}','two':'on ok m {} on error {m} {}','fin':'on ok m {} finally {set y 3}','nov':'on ok {} {set m 2}','num':'on 0 m {}','trp':'trap X m {}','finr':'finally {set m [set z 9]}','rfin':'on ok m {} finally {puts $m}'}
  U={'p':'puts $m','r':'return $m','no':'return [set z 0]','c':'if {[info exists m] && $m ne ""} {puts "<$m>"} else {puts none}','res':''}
  for b,x in B.items():
    for h,y in H.items():
      for u,z in U.items():
        P[f'T.{h}.{b}.{u}']='proc g {x} {return $x}\nproc p {k} {set z 0; '+f'try {{{x}}} {y}; {z}'.rstrip('; ')+'}\nputs [catch {p 1} m]$m\n'
        P[f'T.{h}.{b}.{u}.v']='proc g {x} {return $x}\nproc p {k} {set z 0; '+f'set q [try {{{x}}} {y}]; append q /; {z}'.rstrip('; ')+'; return $q}\nputs [catch {p 1} m]$m\n'
# tclvm: escapes at the end of a nested command
X={}
E={'sp':'\\ ','tab':'\\\t','semi':'\\;','br':'\\]','nl':'\\\n','bs':'\\\\','dsp':'\\  ','bssp':'\\\\ ','hex':'\\x20','sptr':'\\ \\ ','q':'"\\ "','b':'{ }','dol':'\\$','oct':'\\040'}
K={'pl':'b','v':'$v','o':'${o p}','a':'$a(k)','c':'[g x]','none':'','mix':'b$v'}
CM={'spl':'puts [llength [split $line %s]]','id':'puts <[id %s]>','idn':'puts <[id [id %s]]>','ret':'puts [r]','q':'puts "x[id %s]y"','cond':'if {[string length [id %s]] > 1} {puts long} else {puts short}','two':'puts <[id %s][id %s]>','ex':'puts [expr {[string length [id %s]]}]','sp2':'puts <[ id %s ]>','sem':'puts <[set z 1; id %s]>'}
for e,x in E.items():
  for k,y in K.items():
    for c,z in CM.items():
      w=y+x
      X[f'X.{c}.{k}.{e}']='proc g {x} {return $x}\nproc id {x} {return $x}\nproc r {} {set v V; set {o p} O; set a(k) A; return [id '+w+']}\nproc p {line} {set v V; set {o p} O; set a(k) A; '+z.replace('%s',w)+'}\nputs [catch {p "a b c"} m]$m\n'
def tc(c):
    try:r=subprocess.run(c,capture_output=True,text=True,timeout=8)
    except subprocess.TimeoutExpired:return 99,'timeout',''
    return r.returncode,r.stdout,r.stderr.split('\n')[0]
def f(a):
    k,s,b=a;p=f't/{V}-{b}-{k}.tcl';open(p,'w').write(s);w=tc([f'/usr/local/bin/tclsh{V}',p])
    if w[0]==99:return k,'skip',w
    if k[0]=='X':
        g=tc([S+'tclvm-'+b,*os.environ.get('VMA','--tcl-version '+V).split(),p]);return k,('ok' if g[:2]==w[:2] else 'BAD'),(w,g)
    r=subprocess.run([S+'tcl-'+b,'opt','--profile','full','--dialect','tcl'+V,p],capture_output=True,text=True);assert r.stdout,(k,r.stderr)
    open(p+'.o','w').write(r.stdout);g=tc([f'/usr/local/bin/tclsh{V}',p+'.o']);return k,('ok' if g==w else 'BAD'),(w,g)
if __name__=='__main__':
    q={'P':P,'X':X}[sys.argv[1]];i,n=map(int,sys.argv[2].split('/'))
    for b in sys.argv[3:]:
        I=[(k,s,b) for j,(k,s) in enumerate(q.items()) if j%n==i]
        with ThreadPoolExecutor(8) as e:L=list(e.map(f,I))
        bad=[r for r in L if r[1]=='BAD'];open(f'out-{sys.argv[1]}-{V}-{b}-{i}of{n}','w').write('\n'.join(map(str,bad)));fam={}
        for r in bad:x='.'.join(r[0].split('.')[:2]);fam[x]=fam.get(x,0)+1
        print(V,b,len(q),len(L),'skip',sum(r[1]=='skip' for r in L),'wrong',len(bad),fam)
