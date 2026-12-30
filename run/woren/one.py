import sys,os,difflib
import gen,renlib as r
k=sys.argv[1];v=sys.argv[2];f=r.P[k][0]
for a,t in f.items():
    print('---',a);print('\n'.join(f'{i+1:3} {l}' for i,l in enumerate(t.split('\n'))) )
print(r.run(f,v))
