# wtst: does `tcl opt` keep what scripts in tcltest calls do? python3 p.py 8.6 NEW OLD   (SEED, N, SHARE=i/n)
import random,sys,os,re,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:];SEED=int(os.environ.get('SEED','1'));N=int(os.environ.get('N','800'))
R=random.Random(SEED);T='/tmp/steward/run/wtst/t';os.makedirs(T,exist_ok=True)
VS='abcn'
CONST=['1','2','0','07','0x1F','1.50','1e3','true','no','{}','{1 }','{a b}','"1 + 2"','x','-3','{$a}','{[set b 5]}','08']
def v():return R.choice(VS)
def num():return R.choice(['1','2','3','0','07','1.5','$'+v(),'$'+v(),'[set '+v()+']','{a}','"x"','true'])
def ex(d=0):
    if d>1 or R.random()<.3:return num()
    o=R.choice(['+','-','*','/','%','==','eq','<','&&','||','ne','?','**','!','f'])
    if o=='?':return f'({ex(d+1)} ? {ex(d+1)} : {ex(d+1)})'
    if o=='!':return f'!{num()}'
    if o=='f':return f'{R.choice(["int","abs","double"])}({ex(d+1)})'
    return f'({ex(d+1)} {o} {ex(d+1)})'
def exw():
    return R.choice([lambda:'{'+ex()+'}']*4+[lambda:f'${v()}+{R.randint(0,3)}',lambda:f'${v()}',lambda:f'"${v()} * 2"',lambda:f'${v()} + $'+v()])()
def val():
    return R.choice([lambda:R.choice(CONST)]*3+[lambda:f'[expr {exw()}]']*3+[lambda:'$'+v(),lambda:f'"${v()}-${v()}"',lambda:f'[string length ${v()}]',lambda:f'[list ${v()} 1]',lambda:f'[lindex {{p q r}} {R.randint(0,2)}]',lambda:f'[string toupper ab${v()}]',lambda:f'[info exists {v()}]',lambda:f'[f ${v()}]',lambda:f'[llength ${v()}]',lambda:f'[join {{a b}} -]',lambda:f'[catch {{expr {exw()}}}]'])()
def st(d=0):
    k=R.choice(['set']*6+['puts']*4+['incr','unset','append','lappend','if','if','while','for','foreach','catch','error','return','eval','up','up0','proc','switch','expr','ns','trace','glob','break','test'][:None if d<2 else 5])
    if k=='set':return f'set {v()} {val()}'
    if k=='puts':return f'puts "{R.choice("PQR")}:{R.choice(["$"+v(),"[expr {"+ex()+"}]","[info exists "+v()+"]"])}"'
    if k=='incr':return f'incr {v()} {R.choice(["","2","$"+v()])}'
    if k=='unset':return f'unset {R.choice(["","-nocomplain "])}{v()}'
    if k in('append','lappend'):return f'{k} {v()} {val()}'
    if k=='if':return f'if {{{ex()}}} {{{bl(d+1)}}} else {{{bl(d+1)}}}'
    if k=='while':return f'set i 0; while {{$i < {R.randint(0,3)}}} {{{bl(d+1)}; incr i}}'
    if k=='for':return f'for {{set i 0}} {{$i < 2}} {{incr i}} {{{bl(d+1)}}}'
    if k=='foreach':return f'foreach {v()} {{1 2}} {{{bl(d+1)}}}'
    if k=='catch':return f'catch {{{bl(d+1)}}} {R.choice(["","m",v()])}'
    if k=='error':return f'error {val()}'
    if k=='return':return f'return {val()}'
    if k=='eval':return f'eval {{{bl(d+1)}}}'
    if k=='up':return f'uplevel 0 {{{bl(d+1)}}}'
    if k=='up0':return f'uplevel #0 {{{bl(d+1)}}}'
    if k=='proc':return f'proc f {{x}} {{global {v()}; set {v()} 4; return [expr {{{ex().replace("$a","$x").replace("$b","$x").replace("$c","$x").replace("$n","$x")}}}]}}'
    if k=='switch':return f'switch ${v()} {{1 {{{bl(d+1)}}} default {{{bl(d+1)}}}}}'
    if k=='expr':return f'expr {exw()}'
    if k=='ns':return f'namespace eval q {{{bl(d+1)}}}'
    if k=='trace':return f'trace add variable {v()} write tr'
    if k=='glob':return f'set ::{v()} {val()}'
    if k=='break':return R.choice(['break','continue'])
    if k=='test':return f'::tcltest::test in-1 d -body {{{bl(d+1)}}} -match rec -result {{}}'
def bl(d=0):return '; '.join(st(d) for _ in range(R.randint(1,2)))
def scr():return '{\n'+'\n'.join('  '+st() for _ in range(R.randint(1,5)))+'\n}'
def test(i):
    if R.random()<.1:return f'::tcltest::test t-{i} d {R.choice(["","{} ","nosuch "])}{scr()} {{}}'
    o=[]
    if R.random()<.6:o.append('-setup '+scr())
    o.append('-body '+scr())
    if R.random()<.5:o.append('-cleanup '+scr())
    if R.random()<.12:R.shuffle(o)
    if R.random()<.15:o.insert(0,'-constraints '+R.choice(['nosuch','{}','yes']))
    if R.random()<.4:o.append('-returnCodes '+R.choice(['{ok error return}','{0 1 2 3 4}','error','1']))
    o+=['-match rec','-result {}']
    return f'::tcltest::test t-{i} d '+' '.join(o)
PRE='''# @@%05d@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1
'''
def prog(i):
    s=[PRE%i]
    for x in range(R.randint(0,3)):s.append(f'set {v()} {R.choice(CONST)}')
    for x in range(R.randint(1,3)):
        t=test(x);w=R.random()
        if w<.08:t=f'if {{[info exists a]}} {{\n{t}\n}}'
        elif w<.16:t=f'foreach j {{1 2}} {{\n{t}\n}}'
        elif w<.22:t=f'namespace eval z {{\n{t}\n}}'
        elif w<.28:t=f'proc g{x} {{}} {{\n{t}\n}}\ncatch {{g{x}}}'
        elif w<.32:t=f'catch {{\n{t}\n}}'
        s.append(t)
        if R.random()<.5:s.append(f'catch {{{st(1)}}} r; puts "S:$r"')
    s.append('foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}\nputs "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"\n')
    return '\n'.join(s)
P=[(i,prog(i)) for i in range(N)]
si,sn=map(int,os.environ.get('SHARE','1/1').split('/'));P=P[(si-1)::sn]
def run(f):
    try:p=subprocess.run(['tclsh'+V,f],capture_output=True,timeout=10,cwd=T);return p.returncode,[re.sub(rb'(can.t use |cannot use |expected |divide by zero|domain error|argument not in domain|integer value too large).*',rb'ERROR',l) for l in p.stdout.split(b'\n') if re.match(rb'res:|[PQRSEF]:|tr:|(can.t|cannot|expected|missing|invalid|divide|wrong|domain|arg)',l)],re.sub(rb'\n.*',b'',p.stderr,flags=re.S)
    except subprocess.TimeoutExpired:return('timeout',)
def wr(n,s):
    f=f'{T}/{V}.{n}.tcl';open(f,'w').write(s);return f
F={i:wr('%05d'%i,s) for i,s in P}
def opt(a):
    b,m,ids=a
    try:x=subprocess.run(['/home/user/bin/tcl-'+b,'opt',*m,'--dialect','tcl'+V]+[F[i] for i in ids],capture_output=True,text=True,errors='replace',timeout=90).stdout
    except subprocess.TimeoutExpired:
        print('HUNG',b,m,ids[0],'to',ids[-1]);return b,m,{} if len(ids)==1 else {k:v for q in ids for k,v in opt((b,m,[q]))[2].items()}
    g=re.split(r'(?m)^(?=.*# @@\d+@@$)',x);r={}
    for t in g:
        k=re.search(r'# @@(\d+)@@',t)
        if k:r[int(k[1])]=t[t.index('# @@'):]
    return b,m,r
M={'opt':[],'full':['--profile','full']}
I=[i for i,_ in P];C=[I[k:k+40] for k in range(0,len(I),40)]
with ThreadPoolExecutor(4) as e:
    o=dict(zip(I,e.map(lambda i:run(F[i]),I)))
    O=collections.defaultdict(dict)
    for b,m,r in e.map(opt,[(b,m,c) for b in B for m in M.values() for c in C]):O[b,'full' if m else 'opt'].update(r)
    bad={}
    print(V,'seed',SEED,len(I),'programs; tclsh stops early',sum(x[0]!=0 for x in o.values()),'timeouts',sum(x[0]=='timeout' for x in o.values()))
    S=dict(P)
    for (b,m),r in O.items():
        c=[i for i in I if i in r and r[i].split('\n# -------------')[0].strip()!=S[i].strip()]
        rs=dict(zip(c,e.map(lambda i:run(wr(f'%05d.{b}.{m[0]}'%i,r[i])),c)))
        bad[b,m]=w=[i for i in c if rs[i]!=o[i] and o[i][0]!='timeout']
        # tcltest prints a failed script's source, which a rewrite may change: only what the program prints and the error's first line count; rewrites inside a test's scripts, by code
        print(b,m,'missing',len(I)-len(r),'changed',len(c),'wrong',len(w),w[:12])
for m in M:
    if len(B)>1:n,q=set(bad[B[0],m]),set(bad[B[1],m]);print('vs',B[1],m,'WORSE',len(n-q),sorted(n-q)[:12],'better',len(q-n))
