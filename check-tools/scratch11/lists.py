import re,subprocess,glob,sys,collections
from concurrent.futures import ThreadPoolExecutor
K=sorted(f[7:-4] for f in glob.glob('tw/8.6.*.tcl'))
def dg(a):
    b,L=a;r=subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl8.6']+[f'tw/8.6.{k}.tcl' for k in L],capture_output=True,text=True)
    return b,set(re.findall(r"tw/8\.6\.(\S+?)\.tcl:\d+:\d+: \w+ +W210 +Variable 'a'",r.stdout))
D=collections.defaultdict(set)
with ThreadPoolExecutor(4) as e:
    for b,o in e.map(dg,[(b,K[i:i+80]) for b in('w210','b3442') for i in range(0,len(K),80)]):D[b]|=o
def tc(k):
    r=subprocess.run(['tclsh8.6',f'tw/8.6.{k}.tcl'],capture_output=True,text=True,stdin=subprocess.DEVNULL);return k,'"a": no such variable' in r.stdout+r.stderr
with ThreadPoolExecutor(4) as e:T=dict(e.map(tc,sorted(D['b3442']-D['w210'])))
o='/mnt/project-files/release-2.2.8/wtop/'
for n,v in(('own-lost-true',True),('own-gone-false',False)):
    l=[k for k in T if T[k]==v];open(o+n+'.txt','w').write('\n'.join(l)+'\n');print(n,len(l))
    c=collections.Counter()
    for k in l:
        p=k.split('.')
        if p[0]=='1':c[p[1],p[2],p[3]]+=1
    print(sorted(c.items()))
