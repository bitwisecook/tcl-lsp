import subprocess,sys,glob,concurrent.futures as cf,collections,re,pathlib,json
R='/home/user/w3006'; S=pathlib.Path(__file__).parent
fs=[f for p in ('samples/**/*.tcl','samples/**/*.irul*','tests/**/*.tcl','tests/**/*.irul*','rust/**/tests/**/*.tcl') for f in glob.glob(R+'/'+p,recursive=True)]
fs+=glob.glob('/home/user/tcl-lsp/tmp/tcllib-2.0/modules/**/*.tcl',recursive=True)+glob.glob('/home/user/tcl-lsp/tmp/t*/library/**/*.tcl',recursive=True)
fs=sorted({f for f in fs if pathlib.Path(f).stat().st_size<60000 and '/target/' not in f})[::int(sys.argv[1])]
def run(f):
    r=[]
    for b in ('new7','nx2'):
        try:
            o=subprocess.run([str(S/('tcl-'+b)),'opt','--profile','full',f],capture_output=True,text=True,timeout=60,errors='replace').stdout
            d=subprocess.run([str(S/('tcl-'+b)),'diag','--json',f],capture_output=True,text=True,timeout=60,errors='replace').stdout
            r.append((o,sorted(re.findall(r'"code": ?"(\w+)"',d))))
        except subprocess.TimeoutExpired: r.append(('TO',[]))
    return f,r
dif=to=0; dc=collections.Counter()
with cf.ThreadPoolExecutor(2) as ex:
    for f,(a,b) in ex.map(run,fs):
        to+=a[0]=='TO' and b[0]=='TO'
        c=collections.Counter(b[1]); c.subtract(collections.Counter(a[1])); c={k:v for k,v in c.items() if v}
        for k,v in c.items(): dc[k]+=v
        oa,ob=(re.findall(r'^# (O\d+)',x[0],re.M) for x in (a,b))
        if a[0]!=b[0] or c: dif+=1; e=collections.Counter(ob); e.subtract(collections.Counter(oa)); print(f.replace(R,'').replace('/home/user/tcl-lsp/tmp',''),{k:v for k,v in e.items() if v},c)
print(len(fs),'files',dif,'differ',dict(dc),to,'timed out in both')
