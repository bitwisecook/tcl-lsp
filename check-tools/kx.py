import sys,re
sys.argv=['p','9.0','a','b'];sys.path.insert(0,'/mnt/project-files/release-2.2.8/woo11');import p
F={l.split()[1] for l in open('/home/user/out/check-2496112a/kept-9.0.txt') if l.startswith('FALSE kinfo')}
s=set()
for k in sorted(F):
    q=k.split('.')[1]
    if q in('src','import','path','srcproc','obj') and 'catch' not in p.P[k] and 'if 0' not in p.P[k] and q not in s:s.add(q);print('---',k);print(p.P[k])
print({q:sum(k.split('.')[1]==q and 'catch' not in p.P[k] and 'if 0' not in p.P[k] and 'never' not in k for k in F) for q in{k.split('.')[1] for k in F}})
