import subprocess,sys,json,re,os,tempfile,glob
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];F=sys.argv[2:];B=os.path.expanduser("~/src/tcl-lsp-steward/bin/");E=dict(os.environ,LC_ALL="C.UTF-8")
def run(a,d):
    try:r=subprocess.run(a,cwd=d,capture_output=True,timeout=150,env=E,stdin=subprocess.DEVNULL);return r.returncode,r.stdout.decode("utf8","replace"),r.stderr.decode("utf8","replace")
    except subprocess.TimeoutExpired:return "T","",""
def f(p):
    with tempfile.TemporaryDirectory() as d,tempfile.TemporaryDirectory() as e:
        a=run([B+"tclsh"+V,p],d);b=run([B+"tcl-tta","test",p,"--json","--tclsh",B+"tclsh"+V],e)
    m=re.findall(r"Total\s+(\d+)\s+Passed\s+(\d+)\s+Skipped\s+(\d+)\s+Failed\s+(\d+)",a[1]);w=tuple(map(int,m[-1]))[1:] if m else None
    c={"passed":0,"skipped":0,"failed":0};bad=0;ev=[];nol=0
    for l in b[1].splitlines():
        try:j=json.loads(l)
        except Exception:bad+=1;continue
        if j["event"]=="test":c[j["status"]]+=1;nol+="line" not in j
        elif j["event"] not in("start","output"):ev.append({k:v for k,v in j.items() if k!="file"})
    fa=re.findall(r"^==== (\S+) .*FAILED$",a[1],re.M)
    return p,w,(c["passed"],c["skipped"],c["failed"]),a[0],b[0],bad,nol,ev,len(set(fa))
R=list(ThreadPoolExecutor(6).map(f,F));ok=0;nt=0
for p,w,g,ra,rb,bad,nol,ev,fa in R:
    nt+=sum(g)
    if w==g and not bad:ok+=1
    else:print(os.path.basename(p),"tclsh",w,"rc",ra,"| tcl test",g,"rc",rb,"bad",bad,"|",json.dumps(ev)[:230])
print(V,"files",len(F),"equal",ok,"tests",nt,"without line",sum(r[6] for r in R))
