# rt.py new old...: a read of an unset variable before, in and after a nested script that is known only at run time
import subprocess,itertools,re,sys,collections,os
from concurrent.futures import ThreadPoolExecutor
N={'if1':'if 1 $x','ifc':'if {$c} $x','ifel':'if {$c} $x else {list 2}','sw':'switch a [list a $x]','swb':'switch $c $y','sws':'switch $c [list 1 $x default {list 3}]','fe':'foreach q {1} $x','wh':'while {[incr i]<2} $x','for':'for {set k 0} {$k<1} {incr k} $x','ca':'catch $x','ev':'eval $x','ul':'uplevel 0 $x','ns':'namespace eval :: $x','try':'try $x','ti':'time $x','sub':'subst $x','ex':'expr $z','lit':'if 1 {list 1}','cat':'if 1 "$x"','lst':'if 1 [list list $c]','dfor':'dict for {q r} {a 1} $x','ap':'apply [list {} $x]','cmd':'$h $x','lm':'lmap q {1} $x'}
F={'put':'puts [%s]','set':'set r [%s]','st':'%s','ifq':'if {[string length [%s]]} {list 1}','arg':'list a [%s] c','ret':'return [%s]','loop':'foreach g {1 2} {list [%s]}'}
O={'bef':'puts $b\n{}','befl':'list $b\n{}','aft':'{}\nputs $b','befif':'if {$c} {puts $b}\n{}','unset':'set b 1\nunset b\nputs $b\n{}','same':'list $b [%s]','setb':'set b 1\nputs $b\n{}','nob':'{}'}
P={}
for (n,nn),(f,ff),(o,oo) in itertools.product(N.items(),F.items(),O.items()):
    if o=='same':
        if f!='put':continue
        b=oo%nn
    else:b=oo.replace('{}',ff%nn)
    for w,bod in (('w','set b 5'),('n','list 1')):
        P[f'{n}.{f}.{o}.{w}']='proc q {c x y z h i} {\n%s\n}\nif {[catch {q 1 {%s} {1 {%s}} 1+1 eval 0} m]} {puts E:$m}\n'%(b,bod,bod)
os.makedirs('trt',exist_ok=True);K=sorted(P)
for k in K:open(f'trt/{k}.tcl','w').write(P[k])
def tc(k):
    try:r=subprocess.run(['tclsh8.6',f'trt/{k}.tcl'],capture_output=True,text=True,timeout=5,stdin=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:return k,None
    return k,'"b": no such variable' in r.stdout
with ThreadPoolExecutor(5) as e:T=dict(e.map(tc,K))
S={}
for b in sys.argv[1:]:
    S[b]=set()
    def go(L):return subprocess.run(['nice','../../bin/tcl-'+b,'diag','--dialect','tcl8.6']+[f'trt/{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with ThreadPoolExecutor(5) as e:
        for o in e.map(go,[K[i:i+80] for i in range(0,len(K),80)]):S[b]|=set(re.findall(r"trt/(\S+)\.tcl:\d+:\d+: \w+ +W210 +Variable 'b'",o))
# the script's text is run-time data: "aft" may go either way, a read before it is certain
n=sys.argv[1];print(len(K),'raises',sum(map(bool,T.values())),{b:len(v) for b,v in S.items()})
for o in sys.argv[2:]:
    for nm,D in (('ADDED',S[n]-S[o]),('LOST',S[o]-S[n])):
        for tr in (True,False):
            d=[k for k in sorted(D) if bool(T[k])==tr];print(nm,'vs',o,'raises' if tr else 'runs',len(d),*[dict(collections.Counter(k.split('.')[i] for k in d)) for i in (0,2)],d[:4])
