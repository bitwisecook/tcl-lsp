# names.py V BUILD... : for every program of p.py (run it first) what tclsh does and which builds warn -> t/names.json
import subprocess,sys,re,json,glob,os
from concurrent.futures import ThreadPoolExecutor as TP
V,*B=sys.argv[1:];K=sorted(os.path.basename(f)[len(V)+1:-4] for f in glob.glob(f't/{V}.*.tcl'))
def tc(k):
    r=subprocess.run(['tclsh'+V,f't/{V}.{k}.tcl'],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);o=r.stdout+r.stderr
    return k,'raises' if '"a": no such variable' in o else 'runs' if r.returncode==0 and '==== t' not in o else 'other'
c=f't/truth-{V}.json';T=json.load(open(c)) if os.path.exists(c) else None
if not T:
    with TP(4) as e:T=dict(e.map(tc,K))
    json.dump(T,open(c,'w'))
D={}
for b in B:
    go=lambda L:subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f't/{V}.{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with TP(4) as e:D[b]=[k for o in e.map(go,[K[i:i+80] for i in range(0,len(K),80)]) for k in re.findall(r"t/"+re.escape(V)+r"\.(\S+?)\.tcl:\d+:\d+: \w+ +W210 +Variable '(?:::)?a'",o)]
json.dump({'T':T,'D':D},open('t/names.json','w'))
