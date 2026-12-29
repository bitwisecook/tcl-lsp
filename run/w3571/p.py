# p.py V bins...: procedures and code in nested namespace eval bodies (depth 1-4), read and written from inside and outside; rewrites right, warnings equal to the last bin
import subprocess,sys,re,collections,os
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:]
def nest(d,s,alt=False):
    for i in range(d,0,-1):s=f'namespace eval {"::" if alt and i==1 else ""}n{i} {{\n  variable v {i}\n{s}\n  proc g{i} {{}} {{variable v; return $v}}\n}}'
    return s
I={'proc':'proc f {a} {upvar 1 $a x; set x 9; return $x}','procg':'proc f {a} {set ::w 9; return 1}','rd':'proc f {a} {return $::w}','up':'proc f {a} {uplevel 1 {set k 5}}','var':'proc f {a} {variable v; incr v}','cb':'proc f {a} {uplevel #0 $a}','plain':'set k 3; proc f {a} {return $a}','ren':'proc set0 args {return z}; proc f {a} {set0 1}','shadow':'proc set {a args} {return sh}; proc f {a} {set k 1}','unk':'proc f {a} {eval $a}'}
U={'c':'set w 1; set k 1\nputs [%f k]\nset w 2\nputs $k$w','p':'proc p {} {set k 1; set w 4; set r [%f k]; set k2 $k; set k 8; puts $r$k2$k$w}\nset w 0\np','n':'set w 1\nnamespace eval %n {set k 1; puts [f k]; puts [info exists k]; set k 2; puts $k}\nputs $w','s':'set w 1\nputs [%f {set w}]\nset w 5\nputs $w'}
P={}
for d in (1,2,3,4):
  for i in I:
    for u in U:
      for a in (0,1):
        n='::'.join(f'n{x}' for x in range(1,d+1));P[f'{d}.{i}.{u}.{a}']=nest(d,I[i],a)+'\n'+U[u].replace('%f',n+'::f').replace('%n',n)+'\n'
K=sorted(P)
def run(f):
    r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);return r.returncode,r.stdout
def one(k):
    f=f't/{V}.{k}.tcl';open(f,'w').write(P[k]);o=run(f);R={}
    for b in B:
        x=subprocess.run(['../../bin/tcl-'+b,'opt','--profile','full','--dialect','tcl'+V,f],capture_output=True,text=True).stdout
        g=f'{f}.{b}';open(g,'w').write(x);w=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V,f],capture_output=True,text=True).stdout
        R[b]=run(g)==o,x,set(re.findall(r'\.tcl:(\d+:\d+): \w+ +(\w\d+) ',w))
    return k,o,R
with ThreadPoolExecutor(5) as ex:X=list(ex.map(one,K))
print(V,len(K),'fail',sum(o[0]!=0 for k,o,R in X));l=B[-1]
for b in B:
    w=[k for k,o,R in X if o[0]==0 and not R[b][0]];d=[k for k,o,R in X if R[b][1]!=R[l][1]];e=[k for k,o,R in X if R[b][2]!=R[l][2]]
    print(b,'wrong',len(w),w[:8],'other rewrite than',l,len(d),d[:5],'other warnings',len(e),e[:5])
