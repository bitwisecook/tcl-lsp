# wtopb.py: the steward's wtop p.py with 60 files per `tcl diag` call; same programs and same report
import re
s=open('../wtop/p.py').read();a=s.index('def one(k):');b=s.index('def grp(')
new='''def one(k):
    f=f't/{V}.{k}.tcl';open(f,'w').write(P[k]);r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL)
    return k,'raises' if '"a": no such variable' in r.stderr else 'runs' if r.returncode==0 else 'other'
import re
def dg(a):
    b,L=a;r=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f't/{V}.{k}.tcl' for k in L],capture_output=True,text=True);assert 'diagnostics=' in r.stderr
    return b,set(re.findall(r"t/"+re.escape(V)+r"\\\\.(\\\\S+?)\\\\.tcl:\\\\d+:\\\\d+: \\\\w+ +W210 +Variable 'a'",r.stdout))
K=list(P)
with ThreadPoolExecutor(5) as e:
    T=list(e.map(one,K));D={b:set() for b in B}
    for b,o in e.map(dg,[(b,K[i:i+60]) for b in B for i in range(0,len(K),60)]):D[b]|=o
X=[(k,t,{b:k in D[b] for b in B}) for k,t in T]
'''.replace('\\\\\\\\','\\\\').replace('\\\\','\\')
exec(compile(s[:a]+new+s[b:],'wtopb','exec'))
