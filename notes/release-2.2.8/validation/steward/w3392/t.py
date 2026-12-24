import sys,os,collections;sys.path.insert(0,'../w299');import val;from g import P
from concurrent.futures import ThreadPoolExecutor
v,sha,mode=sys.argv[1:4];K=os.environ.get('K','').split();os.makedirs('t',exist_ok=True)
def f(it):
    k,s=it;a=f't/{v}{mode}{k}.tcl';open(a,'w').write(s+'\n');w=val.run(['tclsh'+v,a])
    if mode=='vm':g=val.run(['../w71/tclvm-'+sha,'--tcl-version',v,a])
    else:
        o=val.opt('../w71/tcl-'+sha,v,a);b=a+'o';open(b,'w').write(o.split('\n\n\n# ---')[0]);g=val.run(['tclsh'+v,b])
    return k,w,g
I=[(k,s) for k,s in P.items() if (not K or k.split('.')[0] in K) and not(v=='8.4' and (k.startswith('31') or 'opt' in k or '.l0.' in k))]
n=collections.Counter();b=collections.Counter();out=[]
with ThreadPoolExecutor(4) as e:
    for k,w,g in e.map(f,I):
        c=k[:2];n[c]+=1
        if w!=g:b[c]+=1;out.append(f'{k}: want {w[:70]!r} got {g[:70]!r}')
print(v,sha,mode,{c:f'{n[c]-b[c]}/{n[c]}' for c in n});open(f'out-{v}-{sha}-{mode}','w').write('\n'.join(out))
