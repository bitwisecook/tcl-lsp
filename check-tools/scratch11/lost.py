import subprocess,re,collections,sys,os
from concurrent.futures import ThreadPoolExecutor
V='8.6';d='/tmp/steward/run/wcatch/t/';K=sorted(f[4:-4] for f in os.listdir(d) if f.startswith('8.6.') and re.fullmatch(r'8\.6\.(top|tst)\.\w+\.\w+\.\w+\.\w\.tcl',f))
def tc(k):
    r=subprocess.run(['tclsh8.6',d+f'8.6.{k}.tcl'],capture_output=True,text=True,stdin=subprocess.DEVNULL);return k,'"a": no such variable' in r.stdout+r.stderr
with ThreadPoolExecutor(3) as e:T=dict(e.map(tc,K))
D={}
for b in('p5h','p6'):
    D[b]=set()
    for i in range(0,len(K),80):
        o=subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl8.6']+[d+f'8.6.{k}.tcl' for k in K[i:i+80]],capture_output=True,text=True).stdout
        D[b]|=set(re.findall(r"t/8\.6\.(\S+?)\.tcl:\d+:\d+: \w+ +W210 +Variable '(?:::)?a'",o))
L=[k for k in K if T[k] and k in D['p5h']-D['p6']];print(len(L),collections.Counter(k.split('.')[0] for k in L),collections.Counter(k.split('.')[1] for k in L),collections.Counter(k.split('.')[3] for k in L));print(sum(1 for k in K if k.startswith('tst') and T[k]),'tst raise; warned p5h',sum(1 for k in K if k.startswith('tst') and T[k] and k in D['p5h']),'p6',sum(1 for k in K if k.startswith('tst') and T[k] and k in D['p6']));print(L[::27])
c=collections.Counter()
for k in L:
    q='top'+k[3:];c['top warned p5h' if q in D['p5h'] else 'top silent p5h','top warned p6' if q in D['p6'] else 'top silent p6','top raises' if T.get(q) else 'top no']+=1
print(c);print([k for k in L if 'top'+k[3:] in D['p6']][:12])
import shutil
out='/mnt/project-files/release-2.2.8/wcatch/tcltest-42/';os.makedirs(out,exist_ok=True)
Z=[k for k in L if 'top'+k[3:] in D['p6']]
for k in Z:shutil.copy(d+f'8.6.{k}.tcl',out+f'{k}.tcl')
open(out+'README.md','w').write('# The 42\n\nPrograms of `wcatch` where 63dc6f343d is silent on a read in a tcltest body that raises in tclsh 8.6, while it gives W210 for the same code outside a test (steward: must be back in pull request 7). Name: file.catch.nesting.script.read, see `../p.py`.\n')
print('copied',len(Z))
