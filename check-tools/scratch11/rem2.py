import json,collections
T,D=json.load(open('/tmp/r/rem.json'));F={b:{k for k in v if T[k]=='runs'} for b,v in D.items()}
for b in F:print(b,'false',len(F[b]))
n=F['p5oc'];g=lambda s:(collections.Counter(k.split('.')[0]+'.'+k.split('.')[1] for k in s).most_common(12),collections.Counter(k.split('.')[2] for k in s).most_common(),collections.Counter(k.split('.')[3] for k in s).most_common(24))
for nm,s in(('not on 5 or 6',n-F['p6z']-F['p5h']),('not on 6',n-F['p6z']),('p7z: not on 5 or 6',F['p7z']-F['p6z']-F['p5h'])):print(nm,len(s),g(s),sorted(s)[:12])
