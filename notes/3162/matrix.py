import subprocess,sys,os,concurrent.futures as cf,tempfile,collections
T=os.environ.get('TCL','/home/user/w3162/target/debug/tcl'); PIN='/tmp/claude-0/s/431848719114/scratchpad/pin/tclsh'
# reader: command that reads x (value) from the current frame, printing or returning
R={
 'dollar':r'"puts \$x"','brace-var':r'"puts \${x}"','bset':r'"puts \[set x\]"','bset2':'"puts \\[set\\ x\\]"','uni':r'"puts \u0024x"','hex':r'"puts \x24x"','oct':r'"puts \044x"',
 'splitname':'"puts \\$\\x78"','incr':r'"puts \[incr x\]"','append':r'"puts \[append x 1\]"','semi':r'"set y 1; puts \$x"','cond':r'"if {\$x} {puts \$x}"','info':r'"puts \[info exists x\]"',
 'braced':'{puts $x}','braced-set':'{puts [set x]}','bare-set':'{puts [eval {set x}]}','subst':r'{puts [subst {$x}]}','subst2':r'{puts [subst {[set x]}]}','expr':r'"puts \[expr {\$x+1}\]"',
}
H={'if':'if 1 %s','ifelse':'if 0 {} else %s','eval':'eval %s','uplevel0':'uplevel 0 %s','catch':'catch %s','switch':'switch 1 1 %s','switchb':'switch 1 [list 1 %s]','foreach':'foreach q 1 %s','for':'for {set i 0} {$i<1} {incr i} %s','nested-eval':'set r [eval %s]','nested-catch':'set r [catch %s]','nested-if':'set r [if 1 %s]','ret-eval':'return [eval %s]','cond-catch':'if {[catch %s]} {}','word-eval':'append r [eval %s]','eval2':'eval eval [list %s]','time':'time %s; puts d','foreach-n':'set r [foreach q 1 %s]','switch-n':'set r [switch 1 1 %s]','uplevel-n':'set r [uplevel 0 %s]'}
A={'app-up':'apply {{} {upvar 1 x v; puts $v}}','app-upl':'apply {{} {puts [uplevel 1 {set x}]}}','app-upl2':'apply {{} {uplevel 1 {puts $x}}}','app-upq':'apply "{} {upvar 1 x v; puts \\$v}"','app-list':'apply [list {} {upvar 1 x v; puts $v}]','app-n':'set r [apply {{} {upvar 1 x v; set v}}]; puts $r','app-ret':'return [apply {{} {upvar 1 x v; set v}}]','app-arg':'apply {n {upvar 1 $n v; puts $v}} x','app-def':'apply {{} {upvar x v; puts $v}}','app-if':'if 1 {apply {{} {upvar 1 x v; puts $v}}}','app-nest':'apply {{} {apply {{} {upvar 2 x v; puts $v}}}}','app-abs':'apply {{} {upvar #1 x v; puts $v}}','app-ns':'apply {{} {upvar 1 x v; puts $v} ::}'}
E={'elem':r'if 1 "puts \$a(x)"','elem-set':r'if 1 "puts \[set a(x)\]"','elem-ev':'puts [eval {set a(x)}]','elem-get':r'if 1 "puts \[array get a\]"','elem-br':r'if 1 "puts \${a(x)}"','elem-k':r'set k x; if 1 "puts \$a(\$k)"','elem-u':r'if 1 "puts \u0024a(x)"','elem-up':'apply {{} {upvar 1 a v; puts $v(x)}}','elem-up2':'apply {{} {upvar 1 a(x) v; puts $v}}'}
P={}
for hn,h in H.items():
    for rn,r in R.items():
        c=h%r
        P[f'{hn}/{rn}/live']=f'proc p {{}} {{set x 3; {c}}}\nputs [p]'
        P[f'{hn}/{rn}/over']=f'proc p {{}} {{set x 3; {c}; set x 5; puts $x}}\nputs [p]'
for n,c in A.items():
    P[f'apply/{n}/live']=f'proc p {{}} {{set x 3; {c}}}\nputs [p]'; P[f'apply/{n}/over']=f'proc p {{}} {{set x 3; {c}; set x 5; puts $x}}\nputs [p]'
for n,c in E.items():
    P[f'elem/{n}/live']=f'proc p {{}} {{set a(x) 1; {c}}}\nputs [p]'; P[f'elem/{n}/over']=f'proc p {{}} {{set a(x) 1; {c}; set a(x) 5; puts $a(x)}}\nputs [p]'
if len(sys.argv)>2: exec(open(sys.argv[2]).read())
import re
BATCH=int(os.environ.get('BATCH','12'))
env={**os.environ,'LC_ALL':'C.UTF-8'}
def split(t,n):
    parts=t.split('\x01'); return parts[1:] if len(parts)==n+1 else ['?']*n
def job(a):
    v,items=a; d=tempfile.mkdtemp(dir='/dev/shm'); body=''; pres=set()
    for i,(n,s) in enumerate(items):
        s=re.sub(r'\bproc p\b',f'proc p{i}',s); s=re.sub(r'\[p\b',f'[p{i}',s); s=re.sub(r'(?m)^p$',f'p{i}',s)
        L=s.split('\n'); pre='\n'.join(l for l in L[:-1] if not l.startswith('proc p')); body+=('' if pre in pres else pre+'\n')+'\n'.join(l for l in L[:-1] if l.startswith('proc p')); pres.add(pre); body+=''+f'\nputs -nonewline "\\001"\nputs "rc [catch {{{L[-1]}}} m] $m"\n'
    open(d+'/a.tcl','w').write(body)
    o=subprocess.run([T,'opt','--dialect','tcl'+v,d+'/a.tcl'],capture_output=True,text=True).stdout; open(d+'/b.tcl','w').write(o)
    def run(x):
        try: return split(subprocess.run([PIN+v,x],capture_output=True,text=True,env=env,timeout=15).stdout,len(items))
        except subprocess.TimeoutExpired: return ['timeout']*len(items)
    x,y=[[re.sub(r'\d+(\.\d+)? microseconds','T',t) for t in run(d+f)] for f in('/a.tcl','/b.tcl')]; subprocess.run(['rm','-r',d])
    pr=lambda t:re.findall(r'(?m)^proc p\d+.*$',t); A,B=pr(body),pr(o)
    if len(A)!=len(B): A=B=['?']*len(items)
    return [(v,n,x[i]==y[i],x[i],y[i],B[i] if i<len(B) else '',A[i:i+1]!=B[i:i+1]) for i,(n,s) in enumerate(items)]
vs=sys.argv[1].split(','); L=list(P.items())
with cf.ThreadPoolExecutor(os.cpu_count()) as ex: res=[r for q in ex.map(job,[(v,L[i:i+BATCH]) for v in vs for i in range(0,len(L),BATCH)]) for r in q]
print('unusable',sum(r[3] in('?','timeout') for r in res))
bad=[r for r in res if not r[2]]
print(len(res),'programs',len(bad),'changed;',sum(r[6] for r in res),'rewritten')
c=collections.defaultdict(set)
for v,n,_,x,y,o,_2 in bad: a,b,z=n.split('/'); c[a,z].add(b)
for k,s in c.items(): print(k,sorted(s))
import json; json.dump([(v,n,x,y,o) for v,n,_,x,y,o,_2 in bad],open(os.environ.get('OUT','bad.json'),'w'))
