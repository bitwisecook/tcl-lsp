# false W210 of wcatch by build, saved as sets
import os,re,subprocess,collections,json
from concurrent.futures import ThreadPoolExecutor as X
os.chdir('/tmp/steward/run/wcatch');V='8.6';K=sorted(f[4:-4] for f in os.listdir('t') if f.startswith('8.6.'))
def tc(k):
    r=subprocess.run(['tclsh8.6',f't/{V}.{k}.tcl'],capture_output=True,text=True,stdin=subprocess.DEVNULL);o=r.stdout+r.stderr
    return k,'raises' if '"a": no such variable' in o else 'runs' if r.returncode==0 and '==== t' not in o else 'other'
with X(3) as e:T=dict(e.map(tc,K))
D={}
for b in 'p5oc p7z p6z p5h v227'.split():
    def go(L):return subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl8.6']+[f't/{V}.{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with X(3) as e:D[b]=[k for o in e.map(go,[K[i:i+80] for i in range(0,len(K),80)]) for k in set(re.findall(r"t/8\.6\.(\S+?)\.tcl:\d+:\d+: \w+ +W210 +Variable '(?:::)?a'",o))]
json.dump([T,D],open('/tmp/r/rem.json','w'))
