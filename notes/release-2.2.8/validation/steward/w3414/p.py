# reads and writes in odd word positions: array indexes in return, joined expr words, quoted/subst braces, escaped names
import subprocess,sys,os
from concurrent.futures import ThreadPoolExecutor
S='/Users/jimd/src/tcl-lsp-steward/bin/tcl-';V=os.environ.get('V','8.6')
PRE='array set a {1 one 2 two 7 seven 0 zero x ex}\nproc g {x} {return $x}\n'
P={}
# value expressions that read k (k is 1)
RD={'idx':'$a($k)','idxe':'$a([expr {$k}])','idxs':'$a([set k])','idxq':'"x$a($k)"','idxqe':'"x$a([expr {$k+1}])y"','idxn':'$a([string length $a($k)])','idxg':'$a([g [expr {$k}]])','ge':'[g [expr {$k-1}]]','gge':'[g [g [expr {$k+1}]]]','jn':'[expr {$k} + 1]','jn2':'[expr {$k} + {$k}]','jn3':'[expr 1 + {$k}]','jnq':'[expr "$k" + {$k * 2}]','jni':'[expr {$a($k)} eq {"one"}]','gj':'[g [expr {$k} + 1]]','sub':'[subst {$k}]','subb':'[subst {x {$k} y}]','subc':'[subst -nocommands {[g $k]}]','subcb':'[subst -nobackslashes {{[g $k]}}]','lst':'[list {$k} $k]','esc':'${k}','set':'[set \\x6b]','setq':'[set "\\x6b"]','setu':'[set \\u006b]','ie':'[info exists \\x6b]','idxcat':'[catch {g $a([expr {$k}])} r]','sl':'[string length [expr {$k} * 100]]'}
UL={'ret':'return %s','retc':'return -code ok %s','retd':'return -code ok %s; return $k','retd2':'return %s; return $k','puts':'puts %s','setr':'set r %s; return $r','rs':'return [g %s]','ifc':'if {[string length %s] > 0} {return y}; return n','fe':'foreach q %s {puts $q}','app':'append s %s; return $s','sw':'switch -- %s {1 {return one} default {return d}}'}
ST={'par':'proc p {k} {global a; if {$k == 0} {return z}; set k 1; %s}\nputs [p 3]\n','loc':'proc p {} {global a; set k 1; %s}\nputs [p]\n','calc':'proc p {n} {global a; set k [expr {$n - 2}]; %s}\nputs [p 3]\n','ow':'proc p {} {global a; set k 5; set k 1; %s}\nputs [p]\n','two':'proc p {n} {global a; set j $n; set k $j; %s}\nproc q {n} {set j 1; set k $j; return [expr {0 || $k}]}\nputs [p 1][q 1]\n','late':'proc p {} {global a; set k 1; set r [catch {%s} m]; set k 4; puts $k; return $r$m}\nputs [p]\n'}
for r,x in RD.items():
  for u,t in UL.items():
    for s,z in ST.items(): P[f'R.{r}.{u}.{s}']=PRE+z.replace('%s',t%x)
# writes of i that must be seen
WR={'q':'puts "x {[incr i]}"','qh':'puts "# [incr i]"','qs':'puts "a;[incr i]"','qb':'puts "{[set i 7]}"','qnl':'puts "a\n#[incr i]"','sb':'subst {x {[set i 7]}}','sbn':'subst {{{[incr i]}}}','sbh':'subst {#[incr i]}','sbs':'subst {a; {[incr i]}}','sbq':'subst {"[incr i]"}','sbnc':'subst -nocommands {x {[incr i]}}','sbnv':'subst -novariables {x {[incr i]}}','ix':'puts $a([incr i])','ixq':'puts "$a([incr i])"','ixn':'puts $a([string length [set i 7]])','x':'set \\x69 5','inx':'incr \\x69','xq':'set "\\x69" 5','oct':'set \\151 5','apx':'append \\x69 5','lap':'lappend \\u0069 5','uns':'unset \\x69; set i 9','fe':'foreach \\x69 {4 5} {}','cat':'catch {g 1} \\x69','sc':'scan 44 %d \\x69','reg':'regexp {b+} abb \\x69','jn':'expr [incr i] + {1}','jnb':'expr {[incr i]} + {1}','up':'upvar 0 \\x69 zz; set zz 6'}
SEE={'puts':'puts $i','if':'if {$i == 0} {puts zero} else {puts more}','ex':'puts [expr {$i + 1}]','ret':'return $i','loop':'for {set n 0} {$n < $i} {incr n} {}; puts $n','dead':'set i 3; puts $i'}
WC={'proc':'proc p {} {global a; set i 0; %s; %s}\nputs [catch {p} m]$m\n','top':'set i 0\n%s\n%s\n','cond':'proc p {f} {global a; set i 0; if {$f} {%s}; %s}\nputs [p 1][p 0]\n','cat':'proc p {} {global a; set i 0; catch {%s}; %s}\nputs [p]\n'}
for w,x in WR.items():
  for s,y in SEE.items():
    for c,z in WC.items():
      if c=='top' and s=='ret': continue
      P[f'W.{w}.{s}.{c}']=PRE+z%(x,y)
# array elements under spelled indexes
EL=['a(x y)','a(x\\ y)','a(x\ty)','a(p)','a(p.q)','a(a;b)']
WS={'br':'set {b(x y)} 1','es':'set b(x\\ y) 1','q':'set "b(x y)" 1','h':'set b(x\\x20y) 1','as':'array set b {{x y} 1}','v':'set n {x y}; set b($n) 1'}
RS={'es':'$b(x\\ y)','h':'$b(x\\x20y)','q':'"$b(x y)"','set':'[set {b(x y)}]','sete':'[set b(x\\ y)]','v':'$b($n)','ie':'[info exists {b(x y)}]','iee':'[info exists b(x\\ y)]','ag':'[array get b]'}
for w,x in WS.items():
  for r,y in RS.items():
    for c,z in {'l':'proc p {} {set n {x y}; %s; set z %s; return $z}\nputs [p]\n','o':'proc p {} {set n {x y}; %s; puts %s; set {b(x y)} 2; return [lindex [array get b] 1]}\nputs [p]\n','t':'set n {x y}\n%s\nputs %s\n'}.items(): P[f'E.{w}.{r}.{c}']=z%(x,y)
def run(f):
    try: r=subprocess.run([f'/usr/local/bin/tclsh{V}',f],capture_output=True,text=True,timeout=5)
    except subprocess.TimeoutExpired: return 99,'timeout',''
    return r.returncode,r.stdout,r.stderr.split('\n')[0]
def f(a):
    k,s,b=a;p=f't/{V}-{b}-{k}.tcl';open(p,'w').write(s);w=run(p)
    if w[0]: return k,'skip',w
    o=subprocess.run([S+b,'opt','--profile','full','--dialect','tcl'+V,p],capture_output=True,text=True).stdout
    open(p+'.o','w').write(o);g=run(p+'.o');return k,('ok' if g==w else 'BAD'),(w,g)
if __name__=='__main__':
    i,n=map(int,sys.argv[1].split('/'))
    for b in sys.argv[2:]:
        I=[(k,s,b) for j,(k,s) in enumerate(P.items()) if j%n==i]
        with ThreadPoolExecutor(8) as e:R=list(e.map(f,I))
        bad=[r for r in R if r[1]=='BAD'];open(f'out-{V}-{b}-{i}of{n}','w').write('\n'.join(map(str,bad)))
        fam={}
        for r in bad: x='.'.join(r[0].split('.')[:2]);fam[x]=fam.get(x,0)+1
        sk={}
        for r in R:
            if r[1]=='skip': x='.'.join(r[0].split('.')[:2]);sk[x]=sk.get(x,0)+1
        print(V,b,len(P),len(R),'run',sum(r[1]!='skip' for r in R),'wrong',len(bad),fam,'skip',sk)
