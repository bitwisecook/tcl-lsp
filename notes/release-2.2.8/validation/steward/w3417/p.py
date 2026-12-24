# scripts that a variable, a list, a helper or a map carries: opt and minify against the original
import subprocess,sys,os,itertools,re
from concurrent.futures import ThreadPoolExecutor
S='/Users/jimd/src/tcl-lsp-steward/bin/tcl-'
V=os.environ.get('V','8.6');TS=f'/usr/local/bin/tclsh{V}'
# body run while x=3,y=0 are locals
BODY={'put':'puts $x','puta':'puts "v=$x"','inc':'incr x; puts $x','set':'set y $x; puts $y','dead':'set y 7; set y $x; puts $y','exp':'puts [expr {$x+1}]','cond':'if {$x > 2} {puts big} else {puts small}','loop':'foreach k {1 2} {incr x $k}; puts $x','nest':'eval {puts $x}','two':'set y 5; puts $y$x','uns':'unset x; puts [info exists x]','str':'append x ab; puts [string length $x]'}
CAR={'var':'set c {%s}; eval $c','vvar':'set c {%s}; set d $c; eval $d','help':'h {%s}','help2':'h2 {%s}','helpv':'set c {%s}; h $c','lst':'eval [list eval {%s}]','lstv':'set c [list eval {%s}]; eval $c','upl':'uplevel 0 {%s}','uplv':'set c {%s}; uplevel 0 $c','cat':'catch {%s}','catv':'set c {%s}; catch $c','ifv':'set c {%s}; if 1 $c','forv':'set c {%s}; foreach q {1} $c','twice':'h {%s}; set x 8; set y 1; h {puts $x$y}','app':'set c {%s}; append c {; puts end}; eval $c','sub':'eval [subst -nocommands -novariables {%s}]','tim':'set c {%s}; time $c'}
CTX={'proc':'proc p {} {\n    set x 3\n    set y 0\n    %s\n    puts $x\n}\ncatch p m; puts $m\n','cm':'# a comment line\nproc other {a b} {return $a$b}\nproc p {} {set x 3; set y 0; %s; return ok}\nputs [p][other 1 2]\n','top':'set x 3\nset y 0\n%s\nputs [info exists x]\n','twop':'proc q {} {set x 4; set y 0; %s; return 1}\nproc p {} {set x 3; set y 0; %s; return 2}\nputs [p][q]\n','ns':'namespace eval nn {proc p {} {set x 3; set y 0; %s; return ok}}\nputs [nn::p]\n'}
PRE='proc h {b} {uplevel 1 $b}\nproc h2 {b} {h {set zz 1}; uplevel 1 $b}\n'
P={}
for (a,b),(c,d),(e,f) in itertools.product(BODY.items(),CAR.items(),CTX.items()):
    w=d%b;P[f'{a}.{c}.{e}']=PRE+(f.replace('%s',w))
def run(f):
    r=subprocess.run([TS,f],capture_output=True,text=True,timeout=20);return r.returncode,r.stdout,r.stderr.split('\n')[0]
MODE={'opt':['opt','--profile','full','--dialect','tcl'+V],'min':['minify','--aggressive']}
def f(a):
    k,s,b,m=a;p=f't/{V}-{b}-{m}-{k}.tcl';open(p,'w').write(s);w=run(p)
    if w[0]: return k,'skip',None
    o=subprocess.run([S+b]+MODE[m]+[p],capture_output=True,text=True).stdout
    open(p+'.o','w').write(o);g=run(p+'.o');return m+':'+k,('ok' if g==w else 'BAD'),(w,g)
if __name__=='__main__':
    part,b=sys.argv[1],sys.argv[2];i,n=map(int,part.split('/'))
    I=[(k,s,b,m) for j,((k,s),m) in enumerate(itertools.product(P.items(),MODE)) if j%n==i]
    with ThreadPoolExecutor(8) as e:R=list(e.map(f,I))
    bad=[r for r in R if r[1]=='BAD'];open(f'out-{V}-{b}-{i}of{n}','w').write('\n'.join(map(str,bad)))
    print(V,b,part,'of',2*len(P),':',len(R),'run',sum(r[1]!='skip' for r in R),'wrong',len(bad))
