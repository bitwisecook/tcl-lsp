# p.py V bins...: a script in brackets that runs in a namespace, `[namespace eval n {f …}]`. A name there must resolve in n first, then globally.
# 1. W123/E00x (with --enable W123) against what tclsh raises. 2. opt / minify output behaves as the original. FORM = nesting of the brackets.
import sys,os,re,subprocess,itertools,collections
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:];R=os.environ.get('ROOT','/tmp/steward');T=f'{R}/bin/tclsh{V}';os.makedirs('t',exist_ok=True)
D={ # definitions: which f exists where
'n':'namespace eval n {proc f {a} {return n$a}}','q':'namespace eval n {}\nproc ::n::f {a} {return n$a}','both':'proc f {a} {return g$a}\nnamespace eval n {proc f {a} {return n$a}}','glob':'proc f {a} {return g$a}\nnamespace eval n {}',
'none':'namespace eval n {}','ar':'proc f {a b} {return g$a$b}\nnamespace eval n {proc f {a} {return n$a}}','eff':'proc f {a} {return $a}\nnamespace eval n {proc f {a} {set ::x 9; return $a}}','eff2':'proc f {a} {set ::x 9; return $a}\nnamespace eval n {proc f {a} {return $a}}',
'up':'proc f {a} {return $a}\nnamespace eval n {proc f {a} {upvar #0 x y; incr y; return $a}}','ren':'namespace eval n {proc f0 {a} {return n$a}; rename f0 f}','imp':'namespace eval m {proc f {a} {return m$a}; namespace export f}\nnamespace eval n {namespace import ::m::f}','kid':'namespace eval n::k {proc f {a} {return k$a}}',
'sh':'namespace eval n {proc f {a} {return n$a}; proc string {args} {set ::x 7; return s}}','var':'namespace eval n {variable x 3; proc f {a} {variable x; incr x; return $x}}'}
C={'f1':'f 1','f2':'f 1 2','set':'set r [f 1]; set r','kf':'k::f 1','abs':'::n::f 1','str':'string length abc','v':'set ::x 5; f 1','two':'f 1; f 2'}
W={'plain':'set o [namespace eval n {@}]','puts':'puts [namespace eval n {@}]','quo':'set o "a[namespace eval n {@}]b"','bare':'namespace eval n {@}','deep':'set o [list [namespace eval n {@}]]','if':'if {[namespace eval n {@}] ne ""} {set o 1}','ex':'set o [expr {[namespace eval n {@}] eq "n1"}]','ine':'set o [namespace inscope n {@}]','abs':'set o [namespace eval ::n {@}]','cat':'set o [catch {namespace eval n {@}} m]; append o $m','nest':'set o [namespace eval n {namespace eval k {}; set z [namespace eval ::n {@}]}]','ev':'set o [eval {namespace eval n {@}}]','up':'set o [uplevel #0 {namespace eval n {@}}]','if1':'set o [if 1 {namespace eval n {@}}]'}
P={}
for (d,x),(c,y),(w,z) in itertools.product(D.items(),C.items(),W.items()):
    for pl in 'tp':
        b=z.replace('@',y);s=x+'\nset x 1\nset o {}\n'
        s+=(b+'\n' if pl=='t' else 'proc run {} {\nupvar #0 x x\nset x 1\nset o {}\n'+b+'\nputs "$x $o"\n}\nrun\n')+'puts "$x $o"\n';P[f'{d}.{c}.{w}.{pl}']=s
i,n=map(int,os.environ.get('SHARE','1/1').split('/'));K=sorted(P)[i-1::n]
def tc(p):
    r=subprocess.run([T,p],capture_output=True,text=True,timeout=20);return r.stdout,r.returncode,r.stderr
def f(k):
    p=f't/{V}-{k}.tcl';open(p,'w').write(P[k]);w=tc(p);o={}
    ins='cat' in k.split('.')
    for b in B:
        t=f'{R}/bin/tcl-{b}';g=subprocess.run([t,'diag','--enable','W123','--dialect','tcl'+V,p],capture_output=True,text=True).stdout
        g=sorted({m[1] for m in re.finditer(r': \w+ +(W123|E00\d) ',g)});bad=[]
        for h in ('opt','minify'):
            q=f't/{V}-{b}-{h}-{k}.tcl';open(q,'w').write(subprocess.run([t,h,'--dialect','tcl'+V,p],capture_output=True,text=True).stdout)
            if w[1]==0 and tc(q)[:2]!=w[:2]:bad.append(h)
        o[b]=(g,bad)
    e=w[2]+w[0];return k,('E' if 'wrong # args' in e else 'U' if 'invalid command name' in e else '-'),o
with ThreadPoolExecutor(int(os.environ.get('J','6'))) as e:Z=list(e.map(f,K))
print(V,len(Z),collections.Counter(w for _,w,_ in Z))
for b in B:
    fa=[(k,o[b][0]) for k,w,o in Z if w=='-' and o[b][0]];ok=sum(1 for k,w,o in Z if w=='E' and any(c[0]=='E' for c in o[b][0]) or w=='U' and 'W123' in o[b][0]);un=[k for k,w,o in Z if w=='E' and 'W123' in o[b][0]];wr=[k for k,w,o in Z if o[b][1]]
    print(' ',b,'false',len(fa),dict(collections.Counter(c for _,g in fa for c in g)),'by form',dict(collections.Counter(k.split('.')[2] for k,_ in fa)),'| true',ok,'| W123 for a known command',len(un),'| rewrite wrong',len(wr),wr[:8]);print('    ',[k for k,_ in fa[:8]])
