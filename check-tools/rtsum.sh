#!/bin/bash
# rtsum.sh OUT NEW OLD SHARE : the runtime sets in one table, each runtime against its own older build
O=/home/user/out/$1; cd /tmp/steward/run/wrt; for V in 8.4 8.5 8.6 9.0 9.1; do for e in vm rs; do [ -e out-$V-$e-$2-$4 ] && python3 - $V $e $2 $3 $4 <<'P'
import sys,ast
V,e,n,o,s=sys.argv[1:];r=lambda b:{ast.literal_eval(l)[0]:l for l in open(f'out-{V}-{e}-{b}-{s}') if l.strip()}
a,b=r(n),r(o);w=sorted(set(a)-set(b));print('wrt',V,e,'wrong',len(a),'was',len(b),'WORSE',len(w),w[:9])
P
done; done
grep -H "WORSE" $O/{own-rt,wlink,wdict,wdict-big}-*.txt | sed "s|$O/||" | cut -c1-170
