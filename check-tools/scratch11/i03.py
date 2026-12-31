# partial verdict from the files i03 has already written
import glob,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
V,b=sys.argv[1:]
K=[f[4+0:].split(f'.{b}.m.tcl')[0][len(V)+0-0:] for f in []]
K=[f.split('/')[-1][len(V)+1:-len(f'.{b}.m.tcl')] for f in glob.glob(f'/tmp/steward/run/i03/t/{V}.*.{b}.m.tcl')]
def run(f):
    r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);return r.returncode,r.stdout
def g(k):
    d=f'/tmp/steward/run/i03/t/{V}.{k}';o=run(d+'.tcl');return [(k,a) for a in 'om' if run(f'{d}.{b}.{a}.tcl')!=o]
with ThreadPoolExecutor(3) as e:L=[x for r in e.map(g,K) for x in r]
print(V,b,len(K),'wrong',len(L),collections.Counter(k.split('.')[1]+a for k,a in L),L[:15])
