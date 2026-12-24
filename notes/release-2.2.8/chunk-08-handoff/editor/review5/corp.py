# corp.py START STEP SECONDS
import subprocess,sys,glob,collections,re,pathlib,json,time,concurrent.futures as cf
M='/tmp/claude-0/s/409314351984/scratchpad/m/'; T='/home/user/tcl-lsp/tmp'
fs=glob.glob(T+'/tcllib-2.0/modules/**/*.tcl',recursive=True)+glob.glob(T+'/t*/library/**/*.tcl',recursive=True)+glob.glob('/home/user/w3006/samples/**/*.tcl',recursive=True)
fs=sorted({f for f in glob.glob('/home/user/w3006/samples/**/*.tcl',recursive=True)+glob.glob('/home/user/w3006/samples/**/*.irul*',recursive=True) if pathlib.Path(f).stat().st_size<40000})
n=len(fs); fs=fs[int(sys.argv[1])::int(sys.argv[2])]; t0=time.time()
def run(f):
    if time.time()-t0>float(sys.argv[3]): return f,None
    r=[]
    for b in('tcl-base','tcl-new3'):
        a=time.time()
        try:
            o=subprocess.run([M+b,'opt','--profile','full',f],capture_output=True,text=True,timeout=40,errors='replace')
            t=time.time()-a
            d=subprocess.run([M+b,'diag','--json',f],capture_output=True,text=True,timeout=40,errors='replace')
            r.append((o.stdout,collections.Counter(re.findall(r'"code": ?"(\w+)"',d.stdout)),t,o.returncode,d.returncode,o.stderr[-200:]))
        except subprocess.TimeoutExpired: r.append(('TO',collections.Counter(),99,0,0,''))
    return f,r
done=dif=0; tot=[0,0]
with cf.ThreadPoolExecutor(2) as ex:
    for f,r in ex.map(run,fs):
        if not r: continue
        done+=1; a,b=r; tot[0]+=a[2]; tot[1]+=b[2]
        c={k:b[1][k]-a[1][k] for k in set(a[1])|set(b[1]) if a[1][k]!=b[1][k]}
        if a[0]!=b[0] or c or a[3:5]!=b[3:5] or 'panic' in b[5] or b[2]>1.7*a[2]+.3:
            dif+=1; print(f.replace(T,''),'OPTDIFF' if a[0]!=b[0] else '',c,'%.2f %.2f'%(a[2],b[2]),a[3:5],b[3:5],b[5] if 'panic' in b[5] else '')
print(n,'total',done,'done',dif,'differ','time old/new %.1f %.1f'%tuple(tot))
