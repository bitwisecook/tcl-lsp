from h2 import *; import g1,pickle
P=g1.progs(g1.b85+g1.b86)
b=sweep([(p,'8.6') for p in P]); pickle.dump(b,open('g1.pk','wb'))
seen={}
for r in b: seen.setdefault((r[0],r[1].split('set n 41\n')[1].split('\n')[0]),[]).append(r)
for k in sorted(seen): print(k[0],len(seen[k]),k[1])
