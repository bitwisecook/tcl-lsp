import sys,pickle; from b import *
r=pickle.load(open(sys.argv[1],'rb'))
for x in r:
    if not ok(x,'k9'): sh(x)
print('#### diag');c=Counter()
sh2=Counter()
for x in r:
    a,k,j=[set(x['dg'][b]) for b in('k9','k7','j1')]
    for t in a-k: c['+k7',t[0], t in j]+=1; 
    for t in k-a: c['-k7',t[0],t in j]+=1
    ky=tuple(sorted({('+',t[0]) for t in a-k}|{('-',t[0]) for t in k-a}))
    if ky and sh2[ky]<int(sys.argv[2]):
        sh2[ky]+=1; print('=====',x['ver'],ky,x['o']);print(x['src']); print(' +',a-k,' -',k-a, ' j1:',(a^k)&j)
print(c)
