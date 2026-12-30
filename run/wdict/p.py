# p.py V new old...: random programs on dictionaries in both runtimes against tclsh: order after unset and set, values shared by variables, lists,
# arrays, arguments and inner dictionaries while one of them changes, changes during `dict for`, duplicate keys, `dict with` and `dict update` with errors.
# Every step prints every variable. SEED and N (programs) choose the draw, SHARE=i/n runs a part. Tcl 8.5 and later.
import sys,os,random,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];v=float(V);R=random.Random(int(os.environ.get('SEED','1')));os.makedirs('t',exist_ok=True)
K=['a','b','c','d','k1','1','01','{}','{x y}','n'];VAL=['1','2','x','{}','{p q}','{a 1 b 2}','{a 1 b 2 a 3}','{b 9 a {c 1 d 2}}','010','{n {n {n 1}}}','{odd}','[list a 1 {b c} 2]','{a  1   b 2}','{\n}']
D=['A','B','C'];k=lambda:R.choice(K);d=lambda:R.choice(D);val=lambda:R.choice(VAL+['$A','$B','$C','$L'])
path=lambda:' '.join(k() for _ in range(R.choice([1,1,1,2,2,3])))
def inner():
    x=d();return R.choice([f'dict set {x} {path()} {val()}',f'dict unset {x} {path()}',f'dict lappend {x} {k()} {val()}',f'set {x} {val()}',f'unset -nocomplain {x}',f'dict append {x} {k()} z',f'dict incr {x} {k()}','break','continue','error boom',f'set {d()} ${x}','return early',f'lappend {x} q',f'append {x} " z 1"',f'dict set {x} $kk $vv',f'dict unset {x} $kk',f'dict set {x} new$kk 1'])
def op():
    x,y=d(),d();r=R.random()
    if r<.13:return f'set {x} {val()}'
    if r<.22:return f'set {x} ${y}'
    if r<.27:return f'set {x} [dict create {" ".join(k()+" "+val() for _ in range(R.randint(0,5)))}]'
    if r<.40:return f'dict set {x} {path()} {val()}'
    if r<.49:return f'dict unset {x} {path()}'
    if r<.51:return f'dict unset {x} {(q:=k())}; dict set {x} {q} back'
    if r<.55:return f'dict lappend {x} {k()} {val()} {val()}'
    if r<.58:return f'dict incr {x} {k()} {R.choice(["","2","-1","x"])}'
    if r<.61:return f'dict append {x} {k()} {R.choice(["z","{ w 1}"])}'
    if r<.69:return f'dict for {{kk vv}} ${x} {{puts -nonewline "<$kk=$vv>"; {inner()}; {inner()}}}'
    if r<.77:
        b=R.choice(['set a 5','unset -nocomplain a','set b $a; set a $b','error boom','append a z','set zz 1',f'set {x} other',f'unset {x}',f'dict set {x} a 7',f'dict set {x} new 7',f'set {y} ${x}','lappend b 1','return early','unset -nocomplain b; set b 3','dict set a c 1'])
        return f'dict with {x} {R.choice(["","","a","b","a c"])} {{{b}}}; unset -nocomplain a b c d n'
    if r<.84:
        b=R.choice(['set u 5','unset u','unset u; set w 1','error boom',f'set {x} other',f'unset {x}',f'dict set {x} q 7','append u z; lappend w 1',f'set {y} ${x}','return early','set w $u','break'])
        return f'dict update {x} {k()} u {k()} w {{{b}}}; unset -nocomplain u w'
    if r<.87:return f'set {x} [dict merge ${x} ${y}]'
    if r<.885:return f'set {x} [dict remove ${y} {k()} {k()}]'
    if r<.90:return f'set {x} [dict replace ${y} {k()} {val()} {k()} {val()}]'
    if r<.915:return f'set {x} [dict filter ${y} {R.choice(["key a*","value 1","key a b","script {kk vv} {string length $vv}","script {kk vv} {if {$kk eq {b}} break; set kk}"])}]'
    if r<.93:return f'set L [list ${x} ${y}]; dict set {x} a in; dict set {y} b out'
    if r<.94:return f'lappend L ${x}; lset L 0 ${y}'
    if r<.95:return f'lappend {x} {k()} {val()}'
    if r<.96:return f'set arr(e) ${x}; dict set arr(e) a el; dict unset arr(e) b; puts $arr(e)'
    if r<.975:return f'puts [chg ${x}]'
    if r<.985:return f'upchg {x}'
    if v>=8.6 and r<.993:return f'set {x} [dict map {{kk vv}} ${y} {{{R.choice(["string length $vv","set vv","if {$kk eq {a}} continue; set vv",f"dict set {y} $kk 1"])}}}]'
    return f'puts [dict size ${x}],[dict keys ${x}],[dict values ${x}],[dict exists ${x} {path()}],[dict get ${x} {k()}]'
SHOW='foreach q {A B C L} {if {[info exists $q]} {puts -nonewline "$q=[set $q]|"}}; puts {}'
PRE='proc chg {x} {set y $x; dict set x a c; dict unset x b; dict lappend y c 1; return $x/$y}\nproc upchg {n} {upvar 1 $n x; set y $x; dict set x up 1; dict unset y a; puts $y}\n'
P={}
for i in range(int(os.environ.get('N','1000'))):
    S=['set A {a 1 b 2 c 3}','set B $A','set C {a {c 1 d 2} b $x}','set L {}']+[op() for _ in range(R.randint(4,14))]
    if i%2:b=''.join(f'puts "{j} [catch {{{s}}} m o]:$m"\n{SHOW}\n' for j,s in enumerate(S))
    else:b=''.join(f'set code [catch {{\n{s}\n}} m]; puts "{j} $code:$m"\n{SHOW}\n' for j,s in enumerate(S))
    P[f'{i:05}']=PRE+(b if i%4<2 else 'proc p {} {\n'+b+'}\np\n')
i,n=map(int,os.environ.get('SHARE','1/1').split('/'));KK=sorted(P)[i-1::n]
def run(c):
    try:r=subprocess.run(c,capture_output=True,text=True,errors='replace',timeout=20,stdin=subprocess.DEVNULL);return r.returncode!=0,r.stdout
    except subprocess.TimeoutExpired:return 'timeout',''
def one(k):
    f=f't/{V}.{k}.tcl';open(f,'w').write(P[k]);w=run(['tclsh'+V,f]);o={}
    for b in B:
        for x,c in (('vm','tclvm-'),('rs','run_script-')):
            g=run(['../../bin/'+c+b]+(['--quiet'] if x=='rs' else [])+['--tcl-version',V,f]);o[x,b]=None if g==w else next(((p,q) for p,q in zip(w[1].split('\n')+['<end>'],g[1].split('\n')+['<end>']) if p!=q),(w[0],g[0]))
    return k,o,w[0]
with ThreadPoolExecutor(5) as e:X=list(e.map(one,KK))
print(V,len(X),'programs, stopped in tclsh',sum(bool(w) for *_,w in X))
for x in('vm','rs'):
    for b in B:
        l=[k for k,o,_ in X if o[x,b]];print(x,b,'wrong',len(l),l[:10])
    for o_ in B[1:]:
        l=[(k,o[x,B[0]]) for k,o,_ in X if o[x,B[0]] and not o[x,o_]];print(' ',x,'WORSE than',o_,len(l),[k for k,_ in l][:20])
    for k,o,_ in [z for z in X if z[1][x,B[0]]][:int(os.environ.get('SHOW','4'))]:print('   ',k,'want',o[x,B[0]][0],'\n      got',o[x,B[0]][1])
