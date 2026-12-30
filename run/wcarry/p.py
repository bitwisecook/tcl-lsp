# p.py V new old...: outside data (stdin) on its way through 1 to 4 carriers to `eval`. tclsh runs each program with `puts INJECTED` on stdin: if it is printed, a T1xx on the sink
# line is true, otherwise false. `true LOST` must be 0. SEED, N.
import sys,os,re,random,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];v=float(V);os.makedirs('t',exist_ok=True);R=random.Random(int(os.environ.get('SEED','1')))
S={'gets':'gets stdin @','getsr':'set @ [gets stdin]','read':'set @ [string trim [read stdin 14]]','cond':'if {[gets stdin @] < 0} {return}','while':'while {[gets stdin @] >= 0} {break}','setn':'set nn [gets stdin @]','catchb':'set rc [catch {gets stdin @}]','catchi':'if {[catch {gets stdin @}]} {return}','expr':'expr {[gets stdin @] >= 0}','elem':'gets stdin ar(k); set @ $ar(k)','proc':'set @ [src]','gl':'srcg; set @ $::gsrc','up':'srcu @','for':'for {set i 0} {$i < 1 && [gets stdin @] >= 0} {incr i} {}'}
# carriers: from ^ to @
C={'set':'set @ $^','re':'regexp {.*} $^ @','re2':'regexp -- {(.*)} $^ -> @','reg':'regsub zz $^ {} @','regv':'set @ [regsub zz $^ {}]','scan':'scan $^ {%[!-~ ]} @','bin':'binary scan $^ a* @','lassign':'lassign [list 1 $^] q@ @','app':'set @ {}; append @ $^','appv':'set @ x; set @ {}; set nn [append @ $^]','lapp':'set @ {}; lappend @ $^; set @ [lindex $@ 0]','dict':'set d@ {}; dict set d@ k $^; set @ [dict get $d@ k]','dictc':'set d@ [dict create a 1 k $^]; set @ [dict get $d@ k]','dictf':'dict for {kk @} [dict create k $^] {}','dictw':'set d@ [dict create @ $^]; dict with d@ {}','fe':'foreach @ [list $^] {}','fe2':'foreach {qq @} [list 1 $^] {}','arr':'set r@(k) $^; set r@(j) 1; set @ $r@(k)','arrset':'array set r@ [list k $^]; set @ $r@(k)','arrget':'set r@(k) $^; set @ [lindex [array get r@] 1]','arrdyn':'set kk k; set r@($kk) $^; set @ $r@(k)','arrdyn2':'set kk k; set r@(k) $^; set @ $r@($kk)','upself':'upvar 0 ^ l@; set @ $l@','upwrite':'upvar 0 @ w@; set w@ $^','uparr':'upvar 0 r@(k) w@; set w@ $^; set @ $r@(k)','id':'set @ [id $^]','store':'store @ $^','stored':'store2 @ $^','byname':'set @ [rd ^]','keep':'set @ $^; keep @','keepc':'set @ $^; set rr [catch {keep @}]','keepi':'set @ $^; if 1 {keep @}','clean':'set @ $^; wipe @','clean2':'set @ $^; set @ {}','cond':'if {[set @ $^] ne {}} {}','condelse':'if {$^ eq {zz}} {set @ {}} else {set @ $^}','clcond':'set @ {}; if {[string length $^] > 1000} {set @ $^}','cat':'set @ "$^"','cat2':'set @ "[string range $^ 0 end]"','ev':'eval {set @ $^}','evl':'eval [list set @ $^]','upl':'uplevel 0 [list set @ $^]','cb':'catch {set @ $^}','cv':'catch {set nn $^} @','tr':'set @ {}; foreach ii {1 2} {set @ $^}','sub':'set @ [subst {$^}]','fmt':'set @ [format %s $^]','lrange':'set @ [lindex [lrange [list a $^] 1 end] 0]','len':'set @ [string length $^]','isint':'set @ 0; if {[string is integer -strict $^]} {set @ $^}','incr':'set @ 0; set nn [use $^ [incr @]]','map':'set @ [string map {zz y} $^]','split':'set @ [join [split $^ ,] ,]','glob':'set ::g@ $^; set @ $::g@','globp':'setg $^; set @ [getg]','tok':'set ::st@(c) $^; set @ [rdtok st@]','othel':'set ::su@(d) $^; set ::su@(c) {}; set @ [rdtok su@]','inc':'set @ $^; use $@ 1','swit':'switch -- a {a {set @ $^} default {set @ {}}}','swit2':'switch -regexp -- $^ {^puts {set @ $^} default {set @ {}}}','res':'proc w@ {} [list return $^]; set @ [w@]','ns':'namespace eval nn@ [list variable x $^]; set @ [set nn@::x]','varn':'set nm @; set $nm $^','varr':'set nm ^; set @ [set $nm]'}
if v>=8.5:C.update({'exp':'lassign [list {*}[list $^]] @','app2':'set @ [apply {x {return $x}} $^]'})
if v>=8.6:C.update({'try':'try {set @ $^} finally {}','lmap':'set @ [lindex [lmap x [list $^] {set x}] 0]','co':'coroutine c@ apply {x {yield; yield $x}} $^; set @ [c@]'})
if v<8.5:
    for k in('dict','dictc','dictf','dictw','lassign'):C.pop(k)
H='''proc src {} {return [gets stdin]}
proc srcg {} {gets stdin ::gsrc}
proc srcu n {upvar 1 $n x; gets stdin x}
proc id x {return $x}
proc store {n x} {upvar 1 $n y; set y $x}
proc store2 {n x} {uplevel 1 [list set $n $x]}
proc rd n {upvar 1 $n y; return $y}
proc keep n {upvar 1 $n y; list 1}
proc wipe n {upvar 1 $n y; set y {}}
proc use {a b} {return $b}
proc setg x {global gg; set gg $x}
proc getg {} {global gg; return $gg}
proc rdtok t {upvar #0 $t s; return $s(c)}
'''
F={'proc':'proc p {} {\n%s}\np\n','top':'%s','ns':'namespace eval ww {\nproc p {} {\n%s}\np\n}\n'}
if v>=8.5:F['lam']='apply {{} {\n%s}}\n'
if v>=8.6:F['meth']='oo::class create K {method m {} {\n%s}}\n[K new] m\n'
P={}
for i in range(int(os.environ.get('N','1500'))):
    s=R.choice(list(S));f=R.choice(['proc']*3+list(F));n=R.choice([1,1,1,2,2,3]);cs=[R.choice(list(C)) for _ in range(n)]
    if f=='top' and 'return' in S[s]:s='gets'
    b=S[s].replace('@','a')+'\n';x='a'
    for y,c in zip('bcd',cs):b+=C[c].replace('@',y).replace('^',x)+'\n';x=y
    h=H;b+='eval $%s ;# SINK\n'%x
    P[f'{i:04}.{f}.{s}.'+'-'.join(cs)]=h+F[f]%b
K=sorted(P)
for k in K:open(f't/{V}.{k}.tcl','w').write(P[k])
def tc(k):
    try:r=subprocess.run(['tclsh'+V,f't/{V}.{k}.tcl'],capture_output=True,text=True,timeout=20,input='puts INJECTED\n'*30)
    except subprocess.TimeoutExpired:return k,'timeout'
    return k,'flow' if 'INJECTED' in r.stdout else 'clean' if r.returncode==0 or 'invalid command name' in r.stderr.split('\n')[0] else 'error'
def dg(a):
    b,L=a;r=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f't/{V}.{k}.tcl' for k in L],capture_output=True,text=True);assert 'diagnostics=' in r.stderr,r.stderr[:300]
    o=set()
    for k,l in re.findall(r'/t/'+re.escape(V)+r'\.(\S+?)\.tcl:(\d+):\d+: \w+ +T1\d\d ',r.stdout):
        if P[k].split('\n')[int(l)-1].endswith('SINK'):o.add(k)
    return b,o
with ThreadPoolExecutor(5) as e:
    T=dict(e.map(tc,K));D={b:set() for b in B}
    for b,o in e.map(dg,[(b,K[i:i+50]) for b in B for i in range(0,len(K),50)]):D[b]|=o
c=lambda l:dict(collections.Counter(x for k in l for x in set(k.split('.')[3].split('-'))).most_common(12))
print(V,len(K),dict(collections.Counter(T.values())))
for b in B:
    m=[k for k in K if T[k]=='flow' and k not in D[b]];f=[k for k in K if T[k]=='clean' and k in D[b]]
    print(b,'silent on true',len(m),c(m),dict(collections.Counter(k.split('.')[2] for k in m).most_common(6)),'| false',len(f),c(f))
for o in B[1:]:
    n=B[0];l=[k for k in K if T[k]=='flow' and k in D[o]-D[n]];x=[k for k in K if T[k]=='clean' and k in D[n]-D[o]]
    print('vs',o,'true LOST',len(l),l[:12],'true NEW',sum(T[k]=='flow' and k in D[n]-D[o] for k in K),'| false NEW',len(x),c(x),x[:10],'false GONE',sum(T[k]=='clean' and k in D[o]-D[n] for k in K))
