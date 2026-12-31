import subprocess,re,itertools,os,sys
os.makedirs('/tmp/r/wbrk/o1',exist_ok=True)
F={'set1':'set q 1','puts':'puts x','two':'set q 1; set z 2','none':'','scanq':'scan $c %c q','lap':'lappend q 1','incr':'incr q','arr':'array set q {a 1}','error':'catch {error x}','strl':'string length $c','proc':'fill q','brk':'set q [set c]','if':'if {$c eq {a}} {set q 1}'}
X={'strl':'string length $r','list':'list $r','cat':'string cat $r x','fmt':'format %s $r','set':'set r','quot':'set z "<$r>"','ex':'expr {$r}','puts':'puts $r','linx':'lindex $r 0'}
O={'ret':'return [%s]','puts':'puts [%s]','setv':'set y [%s]','quo':'puts "a[%s]"','iff':'if {[%s] eq {1}} {puts x}','lst':'puts [list 1 [%s]]','lap':'lappend y [%s]'}
P={}
for (f,a),(x,b),(o,t) in itertools.product(F.items(),X.items(),O.items()):
    k=f'{f}.{x}.{o}';P[k]='proc fill {v} {upvar 1 $v x; set x 1}\nproc p {c} {\n    '+t%((a+'; ' if a else '')+b)+'\n}\np a\n';open(f'/tmp/r/wbrk/o1/{k}.tcl','w').write(P[k])
K=sorted(P);G={}
T={k for k in K if '"r": no such variable' in subprocess.run(['/tmp/steward/bin/tclsh8.6',f'/tmp/r/wbrk/o1/{k}.tcl'],capture_output=True,text=True).stderr}
print('fail in tclsh',len(T),'of',len(K))
for b in sys.argv[1:]:
    r=subprocess.run([f'/home/user/bin/tcl-{b}','diag']+[f'/tmp/r/wbrk/o1/{k}.tcl' for k in K],capture_output=True,text=True).stdout
    G[b]=set(re.findall(r"/o1/([\w.]+)\.tcl:\d+:\d+: \w+ +W210 +Variable 'r'",r));print(b,len(G[b]&T))
for n,i in(('first',0),('read',1),('around',2)):
    print(n,{v:tuple(sum(k in G[b] for k in T if k.split('.')[i]==v) for b in G) for v in sorted({k.split('.')[i] for k in K})})
for b in ('v227','p12a'):print(b,'ret missing:',{f:' '.join(x for x in X if f'{f}.{x}.ret' in T-G[b]) for f in F})
