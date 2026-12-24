import subprocess,sys,os,re,itertools,tempfile
from concurrent.futures import ThreadPoolExecutor
S='/tmp/claude-0/s/297483460055/scratchpad/w71/tclvm-'
P={}
W={'br':'{[x]}','brv':'{$y}','nl':'"\\n"','hex':'"\\x41"','sp':'a\\ b','bres':'{\\n}','sub':'[x]','var':'$y','q':'"a$y[x]b"','qe':'"\\[x\\] \\$y"','bare':'\\[x\\]','emp':'{}','brnl':'{a\nb}','uni':'"\\u00e9"','cont':'{a\\\n  b}','mix':'x\\ty','esc2':'"\\\\n"','qb':'"{[x]}"'}
C={'append':'append s W','append2':'append s W W','lappend':'lappend s W','lappend2':'lappend s W c W','lset':'set s {1 2}; lset s 0 W','dset':'set s {}; dict set s W W','dset2':'set s {}; dict set s k W v','dapp':'set s {k v}; dict append s k W','dlapp':'set s {k v}; dict lappend s k W','set':'set s W','list':'set s [list W W]','concat':'set s [concat W c]','lass':'lassign [list W 2] s','arrs':'set a(W) W; set s [array get a]','ret':'set s [r W]','sw':'switch -- W {{[x]} {set s br} RAN {set s ran} default {set s d}}','cat':'catch {set s W} e','lind':'set s [lindex W 0]','strl':'set s [string length W]','apparr':'append a(k) W; set s $a(k)','lapparr':'lappend a(W) W; set s [array get a]','lset2':'set s {{1 2} 3}; lset s 0 1 W','expr':'set s [expr {W eq "[x]"}]','unset':'set s 1; set a(1) 1; unset a(1); append s W','glob':'global g; append g W; set s $g','upv':'upvar 1 zz s; append s W'}
for (c,b),(w,v) in itertools.product(C.items(),W.items()):
    if c=='expr' and w in('sp','bare','mix'):continue
    P[f'{c}/{w}']='proc x {} {return RAN}\nproc r a {return $a}\nproc p {} {set y Y; %s; return $s}\nputs [catch p m]:[string length $m]:$m'%b.replace('W',v)
for n,e in {'or':'int($x || [q])','and':'int(!$x && [q])','tern':'int($x ? 5 : [q])','tern2':'int(!$x ? [q] : 6)','nest':'abs(int($x || ([q] && [q])))','two':'pow($x || [q], $x ? 2 : [q])','plain':'$x || [q]','ev':'int(!$x || [q])','ev2':'round($x && [q])','mix':'int($x || [q]) + int(!$x && [q])','inner':'$x || int([q])','dbl':'double($x?1:[q])'}.items():
    P['fn/'+n]='proc q {} {puts called; return 1}\nproc p {x} {return [expr {%s}]}\nputs [catch {p 1} m]:$m\nputs [catch {p 0} m]:$m'%e
P['fn/rec']='proc f {n} {return [expr {int($n == 0 ? 1 : [f [expr {$n-1}]] + 1)}]}\nputs [f 3]'
arms={'cat':'puts [catch {} e]','set':'set x 2','none':'','brk':'break','if':'if {1} {set x 3}'}
for (a,b),pre,lst in itertools.product(arms.items(),('','foreach i {} {}; ','if {1} {}; ','foreach i {} {}; if {1} {}; ','foreach i {1 2} {}; while 0 {}; ','catch {}; if {0} {} else {}; '),('switch -- 1 {a {%s} default {set x 1}}','switch -- a {a {%s} default {set x 1}}','switch -- 1 {a {%s}}','if {0} {%s} else {set x 1}','while 0 {%s}','foreach j {} {%s}')):
    P[f'end/{a}/{len(P)}']='proc p {} {%s%s}\nputs [catch p m]:<$m>'%(pre,lst%b)
for n,b in {'fe':'foreach n 7 {switch -- $q {a {puts a} default {puts b}}}','fe2':'foreach n 7 {\n switch -- $q {a {puts a} default {puts b}}\n}','plain':'switch -- $q {a {puts a} default {puts b}}','wh':'while 1 {switch -- $q {a {puts a} default {puts b}}}','if':'foreach n 7 {if {$q} {puts a}}','set':'foreach n 7 {set z $q}','ap':'foreach n 7 {append z $q}','for':'for {set i 0} {$i<1} {incr i} {switch -glob $q {a {puts a}}}'}.items():
    P['ei/'+n]='proc p {} {\n    %s\n}\ncatch p\nputs $::errorInfo'%b
def run(c):
    try:r=subprocess.run(c,capture_output=True,timeout=25);return r.stdout+(b'ERR' if r.returncode else b'')
    except subprocess.TimeoutExpired:return b'TIMEOUT'
v=sys.argv[1];bins=sys.argv[2:];d=tempfile.mkdtemp(dir=os.path.dirname(os.path.abspath(__file__)));os.chdir(d)
P['fn/rec']=P['fn/rec'].replace('puts [f 3]','puts [catch {f 3} m]:$m')
ks=list(P);N=40;ch=[ks[a:a+N] for a in range(0,len(ks),N)]
def f(a):
    i,c=a;n=f'{i}.tcl';open(n,'w',encoding='utf-8').write('\n'.join(f'puts "\\n@@{k}"\n{P[k]}\nproc p {{}} {{}}\ncatch {{unset g}}; catch {{unset zz}}' for k in c)+'\n')
    def sp(o):
        d={}
        for x in o.split(b'\n@@')[1:]:
            k,_,b=x.partition(b'\n');d[k.decode()]=b.strip(b'\n')
        return d
    t=sp(run(['tclsh'+v,n]));m=[sp(run([S+b,'--tcl-version',v,n])) for b in bins]
    return [(k,t.get(k,b'NONE-T'),[x.get(k,b'NONE') for x in m]) for k in c]
with ThreadPoolExecutor(2) as e:R=[r for x in e.map(f,enumerate(ch)) for r in x]
print(v,len(R),'right:',{b:sum(r[1]==r[2][i] for r in R) for i,b in enumerate(bins)})
for i,b in enumerate(bins):
    g={}
    for r in R:
        if r[1]!=r[2][i]:g.setdefault(r[0].split('/')[0],[]).append(r[0].split('/')[1])
    print('  wrong',b,{k:len(x) for k,x in g.items()} if i<len(bins)-1 else g)
if bins:
    for r in [r for r in R if r[1]!=r[2][-1]][:8]:print('   ',r[0],r[1][:90],'|',r[2][-1][:90])
