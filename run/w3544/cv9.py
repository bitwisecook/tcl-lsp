import subprocess,itertools,re,collections
from concurrent.futures import ThreadPoolExecutor
names=['pid','tclLog','puts','clock','string','lindex','format','foo','info','file']
wr={'if':'if {$x} {%s}','ife':'if {$x} {%s} else {set k 1}','foreach':'foreach n $x {%s}','for':'for {set n $x} {$n>0} {incr n -1} {%s}','flat':'%s','while':'while {[gets stdin l]>0} {%s}','switch':'switch $x {a {%s}}','catch':'catch {%s}'}
call={'st':'%s a','br':'puts [%s a]','br2':'puts [list [%s a]]','set':'set s [%s a]'}
ho={'ifc':'if {[catch {set p 1\n%s} e]} {list $p$e}','cs':'catch {set p 1\n%s} e\nlist $p$e','wh':'while {[catch {set p 1\n%s} e]} {list $p$e}','sb':'set q [catch {set p 1\n%s} e]\nlist $p$e'}
wh={'top':'%s','proc':'proc q {x} {%s}'}
P={}
for n,(w,ww),(c,cc),(h,hh),(o,oo),d in itertools.product(names,wr.items(),call.items(),ho.items(),wh.items(),('before','after','with','nodef')):
    b=oo%(hh%(ww%(cc%n)));df='proc %s args {%s}\n'%(n,'return [pid]' if d=='with' else 'return 1')
    P[f'{n}.{w}.{c}.{h}.{o}.{d}']=('set x 1\n' if o=='top' else '')+(b+'\n'+df if d=='after' else b+'\n' if d=='nodef' else df+b+'\n')
import os
os.makedirs('t3419',exist_ok=True)
for k,s in P.items():open(f't3419/{k}.tcl','w').write(s)
K=sorted(P);R={}
for b in ('3419u','1415d'):
    R[b]=set()
    def go(L):return subprocess.run(['nice','../../bin/tcl-'+b,'diag','--dialect','tcl8.6']+[f't3419/{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with ThreadPoolExecutor(4) as e:
        for o in e.map(go,[K[i:i+100] for i in range(0,len(K),100)]):R[b]|=set(re.findall(r"t3419/(\S+)\.tcl:\d+:\d+: \w+ +W210 +Variable '([pe])'",o))
print(len(K),{b:len(v) for b,v in R.items()})
N={k for k,_ in R['1415d']-R['3419u']}
print('new',len(N),'gone',len(R['3419u']-R['1415d']))
for i in range(6):print(collections.Counter(k.split('.')[i] for k in N))
print(sorted(N)[:5])
