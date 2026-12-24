import sys,pickle; from b import *
# lost W210 where the original really failed on that var, or +diag, compact
for f in sys.argv[1:]:
  for x in pickle.load(open(f,'rb')):
    a,k=set(x['dg']['k9']),set(x['dg']['k7'])
    l=[t for t in k-a if t[0]=='W210']; p=[t for t in a-k]
    if l or p: print('LOST' if l else 'GAIN',l,p,x['o'][1][:60]); print('   ','; '.join(x['src'].split('\n')[1:-1]))
