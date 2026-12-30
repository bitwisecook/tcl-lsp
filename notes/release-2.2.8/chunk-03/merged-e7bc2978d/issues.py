"""Run every program in the issues' text before and after `tcl opt`, on the pinned Tcl releases.
usage: issues.py BINARY OUT.json"""
import json,os,re,subprocess,sys,tempfile
from concurrent.futures import ThreadPoolExecutor as T
N=[3296,3338,3345,3570,3340,3297,3347,3406,3407,3436,3437,3507,3566,3085,3344,3089,3636,3637,3638,3667,3668,3670,3672,3686,3408,3654,3655,3666,3678,3605,3567,3660]
R="repos/bitwisecook/tcl-lsp/issues"
cache='/tmp/rp/bodies.json'
if not os.path.exists(cache):
    B={}
    for n in N:
        d=json.loads(subprocess.check_output(["gh","api",f"{R}/{n}"])); c=json.loads(subprocess.check_output(["gh","api",f"{R}/{n}/comments?per_page=100"]))
        B[n]="\n".join([d["body"] or ""]+[x["body"] or "" for x in c])
    json.dump(B,open(cache,'w'))
B=json.load(open(cache)); b=sys.argv[1]
P=[]
for n,t in B.items():
    seen=set()
    for lang,s in re.findall(r"```([\w-]*)\r?\n(.*?)```",t,re.S):
        if lang not in('tcl','') or s in seen or not re.search(r'\b(set|puts|proc|expr|oo::)\b',s) or re.search(r'^\s*(\$ |warning|error\[)',s,re.M): continue
        seen.add(s); P.append((n,s))
    for s in re.findall(r"`([^`\n]*;[^`\n]*)`",t):
        if s not in seen and re.search(r'\b(set|proc)\b',s): seen.add(s); P.append((n,s+"\n"))
def run(v,s):
    with tempfile.TemporaryDirectory() as d:
        open(d+'/p.tcl','w').write(s)
        try: x=subprocess.run(['tclsh'+v,'p.tcl'],capture_output=True,text=True,timeout=10,cwd=d,stdin=subprocess.DEVNULL)
        except subprocess.TimeoutExpired: return 'timeout'
        e=x.stderr.split('\n')[0]
        return x.returncode,x.stdout,re.sub(r'0x[0-9a-f]+','H',e)
def one(a):
    (n,s),v=a
    o=subprocess.run([b,'opt','--profile','full','--dialect','tcl'+v,'-'],input=s,capture_output=True,text=True)
    if o.returncode: return n,v,s,'opt '+str(o.returncode),o.stderr[:200],False
    x,y=run(v,s),run(v,o.stdout); return n,v,s,x,y,x==y
with T(4) as ex: r=list(ex.map(one,[(p,v) for p in P for v in('8.4','8.5','8.6','9.0','9.1')]))
json.dump(r,open(sys.argv[2],'w'))
for n in B:
    m=[x for x in r if x[0]==n]; print(n,len(m)//5,'programs',sum(x[5] for x in m),'of',len(m))
for x in r:
    if not x[5]: print(x[0],x[1],repr(x[2][:300]),x[3],x[4])
