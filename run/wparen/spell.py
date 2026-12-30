# spell.py NEW OLD...: text that looks like a number, quoted or braced in parentheses, in an arm of ?: beside a propagated constant; `tcl opt` output against tclsh 8.4 to 9.1
import subprocess,sys,re,os
from concurrent.futures import ThreadPoolExecutor
B=sys.argv[1:];os.makedirs('t',exist_ok=True)
L=['08','09','0o17','0b11','1_0','0d9','1e400','08.5','0x','1e','Inf','NaN','true','yes','5.','.5','-08','- 5','5 ',' 08','010','0x10','1e3','1.50','+5','','a','é']
S=['("%s")','(("%s"))','({%s})','"%s"','{%s}'];T=['$x eq $b ? "y" : %s','$x eq $b ? %s : %s','$x ne $b && $x ne %s']
C=[(l,s,t) for l in L for s in S for t in T]
def go(V):
    F=[]
    for i,(l,s,t) in enumerate(C):
        f=f't/sp{V}.{i:03}.tcl';q=s%l;F.append(f);open(f,'w').write(f'# @@{i:03}@@\nproc p {{x}} {{set b 5; set c [expr {{{t.replace("%s",q)}}}]; return <$c>}}\nputs [catch {{p 1}} m]:$m\n')
    run=lambda f:subprocess.run(['tclsh'+V,f],capture_output=True,text=True).stdout
    W=[run(f) for f in F];o={}
    for b in B:
        r=subprocess.run(['../../bin/tcl-'+b,'opt','--dialect','tcl'+V]+F,capture_output=True,text=True);D={m[1]:x for x in re.split(r'(?m)^(?=# @@)',r.stdout) if (m:=re.match(r'# @@(\d+)@@',x))}
        assert len(D)==len(F),r.stderr[:200];o[b]=[]
        for i,f in enumerate(F):
            g=f[:-4]+'.'+b+'.out';open(g,'w').write(D[f'{i:03}']);y=run(g)
            if y!=W[i]:o[b].append((i,W[i].strip(),y.strip()[:45]))
    return V,o
with ThreadPoolExecutor(4) as e:
    for V,o in e.map(go,['8.4','8.5','8.6','9.0','9.1']):
        for b in B:print(V,b,'wrong',len(o[b]),'errors',sum(y[:2]=='1:' and w[:2]=='0:' for _,w,y in o[b]))
        for p in B[1:]:
            z={i for i,*_ in o[p]};l=[x for x in o[B[0]] if x[0] not in z];print('  WORSE than',p,len(l));[print('    ',C[i][1]%C[i][0],'in',C[i][2],'want',w,'got',y) for i,w,y in l[:40]]
