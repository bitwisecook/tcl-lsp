import os,sys
sys.path.insert(0,'/mnt/project-files/release-2.2.8/wact');sys.argv=['x','S','8.6']
import gen,pr12
from concurrent.futures import ThreadPoolExecutor
P=gen.P
def f(b):
    with ThreadPoolExecutor(2) as e:return dict(zip(P,e.map(lambda k:{w for w,_,t,*_ in gen.one((k,os.environ['V'],'/home/user/bin/tcl-lsp-server-'+b))[1] if t.startswith('Inline proc')},P)))
n,o=f('p10pr'),f('p10ns')
for k in P:
    if 'ok' in o[k] and not n[k]:
        L=P[k].split('\n');i=[j for j,l in enumerate(L) if 'proc f ' in l][0];print(k,'|',L[i+1].strip(),'|',' / '.join(x.strip() for x in L[i+4:] if x.strip()),'| global g' if L[0].startswith('proc g') else '')
