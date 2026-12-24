import sys,itertools,subprocess
from collections import Counter
sys.argv=['x']+sys.argv[1:]
src=open('/tmp/claude-0/s/431848719114/scratchpad/nx/gen.py').read().replace("main(sys.argv[1],sys.argv[2])","")
exec(src)
F2=['proc w {{}} {{{u}}}\nset n 1\nw\nputs $n\nset n 7\nputs $n\n','proc w {{}} {{upvar 1 n n; {u}}}\nproc p {{}} {{set n 1; w; puts $n; set n 7; puts $n}}\nset n 3\np\nputs $n\n','proc w {{}} {{{u}}}\nproc p {{}} {{set n 1; w; puts $n; set n 7; puts $n}}\nset n 3\np\nputs $n\n']
U2=['puts [%s]','set r [%s]','if {[%s] ne "q"} {puts y}']
A2=A+['uplevel 2 {incr n}','upvar 2 n x; incr x']
T=[(c,a,u,f) for c,a,u,f in itertools.product(C,A2,U2,F2)]
P=[PR+f.format(u=u%(c%a)) for c,a,u,f in T]
for b in sys.argv[1].split(','):
    v=sys.argv[2]
    run=lambda s:(lambda r:(r.stdout,r.returncode))(subprocess.run([S+'pin/tclsh'+v],input=s,capture_output=True,text=True))
    def one(i):
        o=subprocess.run([S+'bin/'+b,'opt','--profile','full','--dialect','tcl'+v,'-'],input=P[i],capture_output=True,text=True).stdout
        return i,run(P[i])!=run(o)
    with ThreadPoolExecutor(4) as e: bad=[i for i,x in e.map(one,range(len(P))) if x]
    print(b,v,len(P),'wrong',len(bad)); 
    print(Counter(T[i][0] for i in bad)); print(Counter(T[i][1] for i in bad)); print(Counter(F2.index(T[i][3]) for i in bad),Counter(T[i][2] for i in bad),flush=True)
