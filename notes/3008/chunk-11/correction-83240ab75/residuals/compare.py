"""Compare fixtures across pinned tclsh and both runtimes: cmp.py ROOT FIXTURE... [--stdin] ; prints mismatches."""
import sys,subprocess,os,concurrent.futures as c
S=os.path.dirname(os.path.abspath(__file__));root=sys.argv[1];fx=[a for a in sys.argv[2:] if not a.startswith('-')]
modes=('file','stdin')
def run(cmd,f,mode):
    try:
        r=subprocess.run(cmd+([os.path.basename(f)] if mode=='file' else []),stdin=open(f) if mode=='stdin' else subprocess.DEVNULL,cwd=os.path.dirname(os.path.abspath(f)),capture_output=True,timeout=50)
        return r.returncode,r.stdout.decode(errors='backslashreplace'),r.stderr.decode(errors='backslashreplace')
    except subprocess.TimeoutExpired: return ('timeout','','')
jobs=[(f,v,m) for f in fx for v in '8.4 8.5 8.6 9.0 9.1'.split() for m in modes]
def one(j):
    f,v,m=j;n=run([f'{S}/pin/tclsh{v}'],f,m)
    return j,n,{'vm':run([f'{root}/target/debug/tclvm','--tcl-version',v],f,m),'rt':run([f'{root}/target-rt/debug/examples/run_script','--quiet','--tcl-version',v],f,m)}
ok=bad=0
for j,n,p in c.ThreadPoolExecutor(4).map(one,jobs):
    for e,r in p.items():
        same=r[:2]==n[:2]
        if same and r[2]==n[2]: ok+=1; continue
        bad+=1; print('MISMATCH' if not same else 'stderr-only',e,*[os.path.basename(j[0])],*j[1:],'status',n[0],r[0])
        a,b=n[1].splitlines(),r[1].splitlines()
        for i in range(max(len(a),len(b))):
            x=a[i] if i<len(a) else '<none>';y=b[i] if i<len(b) else '<none>'
            if x!=y: print('   native:',x[:200],'\n   ours:  ',y[:200])
        if '-e' in sys.argv: print('   nerr:',n[2][-300:],'\n   oerr:',r[2][-300:])
print('ok',ok,'bad',bad)
