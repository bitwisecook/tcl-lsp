import subprocess,re,glob,os,collections
from concurrent.futures import ThreadPoolExecutor
B=os.path.expanduser('~/src/tcl-lsp-steward/bin/tcl-');T=os.path.expanduser('~/src/tcl-lsp-steward/')
fs=[f for r in ('tcllib-src/**/*.test','tcllib-src/**/*.testsuite','tcl/src-9-0-5/tests/*.test') for f in glob.glob(T+r,recursive=True)]
fs+=glob.glob('/tmp/steward-w2/r2286/up/**/*.test',recursive=True)
def d(a):
    t,f=a
    try:o=subprocess.run([B+t,'diag','--dialect','tcl9.0',f],capture_output=True,text=True,errors='replace',timeout=100).stdout
    except Exception:return None
    return {(int(l),v) for l,v in re.findall(r":(\d+):\d+: warning W210\s+Variable '([^']*)'",o)}
with ThreadPoolExecutor(6) as p:
    a=list(p.map(d,[('r227',f) for f in fs]));b=list(p.map(d,[('p12',f) for f in fs]))
print('files',len(fs),'r227',sum(len(x or ()) for x in a),'p12',sum(len(x or ()) for x in b))
for f,x,y in zip(fs,a,b):
    if x is None or y is None: print('timeout',f);continue
    for l,v in sorted(y-x):
        print('NEW',f.replace(T,''),l,v,'|',open(f,errors='replace').read().split('\n')[l-1].strip()[:90])
