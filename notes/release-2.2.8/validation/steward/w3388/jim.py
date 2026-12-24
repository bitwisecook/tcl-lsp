import sys,subprocess,tempfile
sys.argv=['p.py'];import os;os.environ['V']=''
exec(open('p.py').read().split("tiers={")[0])
tiers={'def':[],'cmp':['--compact'],'agg':['--aggressive']}
P['dw2']='proc p {} {set d [dict create alpha 1 beta 5]; dict with d {incr alpha; set beta [expr {$alpha*3}]; set other 4}; return "$d $alpha $beta $other"}\nputs [p]\nproc q {} {set d {in {one 1}}; dict with d in {incr one}; return $d}\nputs [q]'
P['jimref']='proc p {} {set longname 3; set f [lambda {x} {expr {$x*2}}]; puts [$f $longname]}\np\nproc q {{c 0}} {incr c}\nputs [q][q 4]\nproc st {} {{count 5}} {incr count}\nputs [st][st]'
P['jimshort']='proc p {} {set longname 3; set other 4; puts $(($longname+$other)*2); puts [expr {$longname in {3 4}}]}\np'
def one(j):
    k,s=j
    with tempfile.TemporaryDirectory(dir='.') as d:
        a=d+'/a.tcl';open(a,'w').write(s+'\n');w=run(['jimsh',a]);o=[]
        for b in bins:
            for t,f in tiers.items():
                m=subprocess.run([b,'minify',*f,'--dialect','jim',a],capture_output=True,text=True).stdout
                q=d+'/b.tcl';open(q,'w').write(m);g=run(['jimsh',q]);ok=g==w or(' ERR ' in w and ' ERR ' in g and w.split(' ERR ')[0]==g.split(' ERR ')[0]);o.append((b,t,ok,g,m))
        return k,w,o
bins=[S+'/w71/tcl-62b1b7eb7',S+'/w71/tcl-ee628c1da'] if (S:='/tmp/claude-0/s/297483460055/scratchpad') else 0
R=list(ThreadPoolExecutor(4).map(one,P.items()))
print(len(R),'programs; error in original:',[k for k,w,_ in R if ' ERR ' in w])
for b in bins:x=[y for r in R for y in r[2] if y[0]==b];print(b[-9:],len(x),'right',sum(y[2] for y in x))
for k,w,o in R:
    for b,t,ok,g,m in o:
        if b==bins[-1] and not ok:print('BAD',k,t,repr(w[-150:]),'|',repr(g[-150:]))
