import pickle,glob,sys; from b import *
P={(x['src'],x['ver']) for f in glob.glob('*.pk') for x in pickle.load(open(f,'rb'))}
r=campaign(P,bins=('k10','k7','j1'))
c=Counter(); W1=[];D1=[]
for x in r:
    s=''.join('.' if ok(x,b) else 'X' for b in x['res']); c[s]+=1
    if s[0]=='X' and '.' in s[1:]: W1.append(x)
    n=set(x['dg']['k10'] or [])-set(x['dg']['k7'] or [])
    if n: c['newdiag']+=1; D1.append((x,n))
print(len(r),dict(c))
for x in W1[:12]: print('=== WORSE',x['ver'],repr(x['src']),x['o'],x['res']['k10'][1])
for x,n in D1[:25]: print('=== DIAG',x['ver'],repr(x['src']),n)
