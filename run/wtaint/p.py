# p.py new old...: taint of array elements when other elements are written, plain and in nested scripts; T-codes compared, and against the expected value flow
import subprocess,sys,itertools,re,collections,os
SRC='[gets stdin]'
W={'none':'','oth':'set a(k) 1','otht':'set a(k) $t','app':'append a(k) $t','appc':'append a(k) x','lapp':'lappend a(k) $t','incr':'incr a(k)','dyn':'set a($i) $t','dync':'set a($i) 1','clr':'set a(j) 5','appj':'append a(j) $t','aset':'array set a [list k $t]','asetc':'array set a {k 1}','proc':'q a','scan':'scan $t %s a(k)','lass':'lassign $t a(k) z','foreach':'foreach a(k) $t {}','reg':'regexp {.*} $t a(k)'}
N={'pl':'%s','if':'if {$i} {%s}','ev':'eval {%s}','cat':'catch {%s}','evif':'eval [if 1 {%s}]','sub':'set r [if 1 {%s}]','tm':'time {%s}','loop':'foreach m {1 2} {%s}'}
I={'cl':'set a(j) 1','ta':'set a(j) $t'}
U={'ex':'puts [expr $a(j) + 1]','ev':'eval $a(j)','sub':'puts [eval $a(j)]'}
exp=lambda i,w,n:(i=='ta' and not(w=='clr' and n!='if')) or w in('appj',)
P={f'{i}.{w}.{n}.{u}':f'proc q {{v}} {{upvar 1 $v x; set x(k) 1}}\nproc p {{i}} {{\n  set t {SRC}\n  {I[i]}\n  {N[n]%W[w]}\n  {U[u]}\n}}\np 1\n' for i in I for w in W for n in N for u in U}
os.makedirs('t',exist_ok=True);K=sorted(P)
for k in K:open(f't/{k}.tcl','w').write(P[k])
S={}
for b in sys.argv[1:]:
    S[b]=collections.defaultdict(set)
    for x in range(0,len(K),80):
        o=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl8.6']+[f't/{k}.tcl' for k in K[x:x+80]],capture_output=True,text=True).stdout
        for k,l,c in re.findall(r'/t/([^/]+?)\.tcl:(\d+):\d+: \w+ +(T\d+) ',o):
            if l=='6':S[b][k].add(c)
    f=[k for k in K if S[b][k] and not exp(*k.split('.')[:3])];m=[k for k in K if not S[b][k] and exp(*k.split('.')[:3])]
    print(b,len(K),'warn w/o flow',len(f),dict(collections.Counter(k.split('.')[1] for k in f)),'silent with flow',len(m),dict(collections.Counter(k.split('.')[1] for k in m)),dict(collections.Counter(k.split('.')[2] for k in m)))
n=sys.argv[1]
for o in sys.argv[2:]:
    a=[k for k in K if S[n][k]-S[o][k]];g=[k for k in K if S[o][k]-S[n][k]];print('vs',o,'ADDED',len(a),a[:8],'GONE',len(g),[k for k in g if exp(*k.split('.')[:3])][:10],len([k for k in g if exp(*k.split('.')[:3])]),'with flow')
