"""False W308 on programs that tclsh runs without an error, NEW against OLD: python3 w308.py V NEW OLD   (SEED, N, ONLY as in p.py; N per group)
Group add: the called method exists only through the later change. The other groups are p.py's."""
import sys,os,re,subprocess,json,random,shutil,collections
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)));import p
V,A,Bo=sys.argv[1:4];P=p.P;d,o=p.d,p.o
S='oo::class create X {method z args {return x}\nmethod y args {return y}}\n'+('oo::class create Z {classmethod z args {return z}}\n' if p.v>=9 else 'oo::class create Z {self method z args {return z}}\n')
I={'meth':(d,'C',['method z args {return z}']),'fwd':(d,'C',['forward z list']),'mix':(d,'C',['mixin X']),'super':(d,'C',['superclass X']),'unk':(d,'C',['method unknown {n args} {return u}']),'ren':(d,'C',['renamemethod k z']),'exp':(d,'C',['method Z args {return z}','renamemethod Z z','export z']),'ctor':(d,'C',['constructor {} {oo::objdefine [self] method z args {return z}}']),'ctormix':(d,'C',['constructor {} {oo::objdefine [self] mixin X}'])}
K={'selfm':(d,'C',['self method z args {return z}']),'selfb':(d,'C',['self {method z args {return z}}']),'selff':(d,'C',['self forward z list']),'selfx':(d,'C',['self mixin X']),'obj':(o,'C',['method z args {return z}']),'objf':(o,'C',['forward z list']),'objx':(o,'C',['mixin X']),'objunk':(o,'C',['method unknown {n args} {return u}'])}
if p.v>=9:K['cm']=(d,'C',['classmethod z args {return z}']);K['csuper']=(d,'C',['superclass Z'])
b=['method k {} {return k}','method in {} {return [my z 1]}']
M=('create','later','words','helper','ns','if','src','renamed','computed','twice')
p.grp('addi',S,I,['puts [[C new] z 1]','set o [C new]\nputs [$o z 1]','C create o\nputs [o z 1]','puts [[C new] in]','proc r {} {set o [C new]; return [$o z 1]}\nputs [r]','oo::class create D {superclass C}\nputs [[D new] z 1]'],M,cb=b)
p.grp('addc',S,K,['puts [C z 1]','set k C\nputs [$k z 1]','proc r {} {return [C z 1]}\nputs [r]'],M,cb=b)
# calls that fail: a method of the class object asked of an object, the reverse, and a method that nobody has
p.grp('misi',S,I,['puts [[C new] nope 1]','set o [C new]\nputs [$o nope 1]','puts [C z 1]','C create o\nputs [o nope]','proc r {} {set o [C new]; return [$o nope]}\nputs [r]'],M,cb=b)
p.grp('misc',S,K,['puts [[C new] z 1]','set o [C new]\nputs [$o z 1]','puts [C nope 1]','puts [[C new] nope]','C create o\nputs [o z 1]'],M,cb=b)
G=collections.defaultdict(list)
for k in P:
    if re.search(os.environ.get('ONLY','^(addi|addc|cls|inh|fwd|sing|obj|help)'),k):G[re.sub('^help.*','help',k.split('.')[0])].append(k)
n=int(os.environ.get('N','1500'));R=random.Random(int(os.environ.get('SEED','1')));KS=[k for g in G for k in sorted(R.sample(G[g],min(n,len(G[g]))))]
D=f'/tmp/r/w308cmp/{V}';shutil.rmtree(D,ignore_errors=True)
for k in KS:
    t=P[k];os.makedirs(f'{D}/{k}');i=0
    while m:=re.search(r'@SRC@(.*?)@END@',t,re.S):
        i+=1;open(f'{D}/{k}/inc{i}.tcl','w').write(m[1]);t=t[:m.start()]+f'source [file join [file dirname [info script]] inc{i}.tcl]\n'+t[m.end():]
    open(f'{D}/{k}/main.tcl','w').write(t)
open(D+'/drv.tcl','w').write('foreach d [split [read stdin] \\n] {if {$d eq {}} continue\ninterp create i\ni alias exit error exited\ninterp limit i time -seconds [expr {[clock seconds]+8}]\nputs "@@[catch {i eval [list source $d/main.tcl]} m][string match {unknown method*} $m]"\ncatch {interp delete i}}\n')
def truth(ks):
    r=subprocess.run([p.T,D+'/drv.tcl'],input='\n'.join(f'{D}/{k}' for k in ks),capture_output=True,text=True,timeout=300);x=re.findall(r'^@@(\d\d)$',r.stdout,re.M);assert len(x)==len(ks),r.stderr[:200];return x
def diag(a):return json.loads(subprocess.run(['/home/user/bin/tcl-'+a[0],'diag','--json','--dialect','tcl'+V]+[f'{D}/{k}/main.tcl' for k in a[1]],capture_output=True,text=True).stdout)
ch=lambda l:[l[i:i+150] for i in range(0,len(l),150)]
with ThreadPoolExecutor(4) as e:
    W=dict(zip(KS,[x for l in e.map(truth,ch(KS)) for x in l]));ok=[k for k in KS if W[k]==('11' if os.environ.get('TRUE') else '00')];F={}
    for t in(A,Bo):F[t]={f['file'].split('/')[-2]:sorted({(x['line'],x['message'][:80]) for x in f['diagnostics'] if x['code']=='W308'}) for l in e.map(diag,[(t,q) for q in ch(ok)]) for f in l}
f=lambda t:{k for k in ok if F[t].get(k)}
a,c=f(A),f(Bo);print(V,len(KS),'programs, '+('fail with unknown method' if os.environ.get('TRUE') else 'run'),len(ok),'| '+('true' if os.environ.get('TRUE') else 'false')+' W308:',A,len(a),Bo,len(c),'| only',A,len(a-c),'only',Bo,len(c-a))
g=lambda k:re.sub('^help.*','help',k.split('.')[0])
for x in G:print(f'  {x:5} run {sum(g(k)==x for k in ok):5}  {A} {sum(g(k)==x for k in a):5}  {Bo} {sum(g(k)==x for k in c):5}  only {A} {sum(g(k)==x for k in a-c)}')
for n_,s in((f'only {A}',a-c),(f'both',a&c),(f'only {Bo}',c-a)):
    for i,w in((1,'made'),(2,'change'),(3,'route'),(4,'call')):print(n_,w,dict(collections.Counter(k.split('.')[0][:4]+':'+k.split('.')[i] for k in s).most_common(24)))
for k in sorted(a-c):print('NEW',k,F[A][k])
if os.environ.get('TRUE'):
    for k in sorted(c-a):print('LOST',k,F[Bo][k])
