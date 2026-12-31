import json,collections
d=json.load(open('/tmp/steward/run/wcatch/t/names.json'));T=d['T'];D={b:set(v) for b,v in d['D'].items()}
for b in D:print(b,'false',sum(T[k]=='runs' for k in D[b]),'silent',sum(T[k]=='raises' and k not in D[b] for k in T))
n=[k for k in D['p7z']-D['p5h'] if T[k]=='runs'];print(len(n),'new false against 5')
for i in range(5):print(i,collections.Counter(k.split('.')[i] for k in n).most_common(14))
for b in('v227','p7u','p7b','p6z'):print('of these also on',b,len(set(n)&D[b]))
l=[k for k in D['p5h']-D['p7z'] if T[k]=='raises'];print('lost',collections.Counter(k.split('.')[0] for k in l))
L=[k for k in l if k[:3]!='tst'];print(L[:5])
