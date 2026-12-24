# commands inside array indexes and brace-led words: does tcl opt still see their reads and writes?
import subprocess,sys,os,itertools
from concurrent.futures import ThreadPoolExecutor
S='/Users/jimd/src/tcl-lsp-steward/bin/tcl-'
V=os.environ.get('V','8.6');TS=f'/usr/local/bin/tclsh{V}'
PRE='array set d {0 z 1 a 2 b 3 c 7 s x q}; array set e {a 1 b 2 z 0 c 3 s 7 q 0}\n'
# index texts: writers and readers of k
IX={'incr':'[incr k]','set':'[set k 2]','rd':'[set k]','eval':'[eval {incr k}]','expr':'[expr {[incr k]+1}]','nest':'$e($d([incr k]))','lind':'[lindex [list [incr k]] 0]','cat':'[string trim [incr k]]','if':'[if {$k<5} {incr k}]','app':'[string length [append k 1]]','lset':'[lindex [set k 3] 0]','catch':'[catch {incr k}]'}
CT={'puts':'puts $d(@)','set':'set z $d(@); puts $z','q':'puts "v$d(@)w"','brq':'puts "{$d(@)}"','brcmd':'puts "{[set z $d(@)]}"','expr':'puts [expr {$d(@) eq "a"}]','if':'if {$d(@) eq "a"} {puts y} else {puts n}','elif':'if {$n > 9} {puts no} elseif {$d(@) eq "b"} {puts y} else {puts n}','while':'set c 0; while {$d(@) ne "c" && $c < 4} {incr c}; puts $c','for':'for {set c 0} {$d(@) ne "b" && $c<3} {incr c} {puts $c}','fe':'foreach q $d(@) {puts $q$k}','sw':'switch $d(@) {a {puts A$k} b {puts B$k} default {puts D$k}}','ret':'puts [list $d(@) $k]','lapp':'lappend r $d(@); puts $r','catch':'catch {puts $d(@)} m; puts $m','setarr':'set w($d(@)) 1; puts [array names w]','cmd':'h $d(@)','and':'puts [expr {$n > 9 && $d(@) eq "a"}]','tern':'puts [expr {$n > 9 ? $d(@) : 5}]','subst':'puts [subst {$d(@)}]','dq2':'set y "{$d(@) $k"; puts $y'}
AF={'read':'puts $k','ow':'set k 5; puts $k','inc':'incr k; puts $k','none':'','cond':'if {$k > 1} {puts big} else {puts small}'}
P={}
for (i,x),(c,y),(a,z) in itertools.product(IX.items(),CT.items(),AF.items()):
    P[f'{i}.{c}.{a}']=PRE+'proc h {v} {puts <$v>}\nproc f {n} {global d e; set k 1; '+y.replace('@',x)+'; '+z+'}\nf 3\n'
# brace-led words and subst with flags
for n,w in {'b1':'"{[set k 7]}"','b2':'"{$k}"','b3':'"{[incr k] $k}"','b4':'"{a} [set k 9]"','b5':'"{[h $k]"'}.items():
    for a,z in AF.items():
        for h in('puts','set z','lappend z','return'):
            P[f'{n}.{h.split()[0]}.{a}']=PRE+'proc h {v} {return $v}\nproc f {n} {set k 1; '+(h+' '+w+'; '+z if h!='return' else z+'; return '+w)+'}\nputs [f 3]\n'
for fl in('','-nocommands','-novariables','-nobackslashes','-nocommands -novariables'):
    for n,w in {'s1':'{{[set k 7]}}','s2':'{[set k 7]}','s3':'{{$k}}','s4':'{{[incr k]} $k}','s5':'{$d([incr k])}'}.items():
        for a,z in AF.items(): P[f'subst{fl.replace(" ","")}.{n}.{a}']=PRE+'proc f {n} {global d; set k 1; puts [subst '+fl+' '+w+']; '+z+'}\nf 3\n'
def run(f):
    r=subprocess.run([TS,f],capture_output=True,text=True,timeout=20);return r.returncode,r.stdout,r.stderr.split('\n')[0]
def f(a):
    k,s,b=a;p=f't/{V}-{b}-{k}.tcl';open(p,'w').write(s);w=run(p)
    if w[0]: return k,'skip',None
    o=subprocess.run([S+b,'opt','--profile','full','--dialect','tcl'+V,p],capture_output=True,text=True).stdout
    open(p+'.o','w').write(o);g=run(p+'.o');return k,('ok' if g==w else 'BAD'),(w,g)
if __name__=='__main__':
    part,b=sys.argv[1],sys.argv[2];i,n=map(int,part.split('/'))
    I=[(k,s,b) for j,(k,s) in enumerate(P.items()) if j%n==i]
    with ThreadPoolExecutor(8) as e:R=list(e.map(f,I))
    bad=[r for r in R if r[1]=='BAD'];open(f'out-{V}-{b}-{i}of{n}','w').write('\n'.join(map(str,bad)))
    print(V,b,part,len(R),'run',sum(r[1]!='skip' for r in R),'wrong',len(bad))
