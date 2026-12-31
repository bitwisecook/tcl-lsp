import glob,subprocess,random
from concurrent.futures import ThreadPoolExecutor
K=[f[:-len('.p2.m.tcl')] for f in glob.glob('9.0.*.p2.m.tcl')];random.seed(1);K=random.sample(K,60)
def g(k):
    r=[]
    for a,c in (('o',['opt','--profile','full']),('m',['minify','--aggressive'])):
        x=subprocess.run(['/tmp/steward/bin/tcl-b3442',*c,'--dialect','tcl9.0',k+'.tcl'],capture_output=True,text=True).stdout
        if x!=open(f'{k}.p2.{a}.tcl').read():r.append(k+a)
    return r
with ThreadPoolExecutor(4) as e:print(len(K),[x for r in e.map(g,K) for x in r])
