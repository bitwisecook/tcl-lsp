import sys; from b import *
seed,N=int(sys.argv[1]),int(sys.argv[2]); sys.argv=['g',str(seed),'0']
import g
P=set()
while len(P)<N:
    v=R_=random.choice(g.vers); P.add((g.prog(v),v))
r=campaign(P); pickle.dump(r,open(f'c{seed}.pk','wb')); print(summary(r))
