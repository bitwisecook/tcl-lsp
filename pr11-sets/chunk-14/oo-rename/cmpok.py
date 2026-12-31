import sys,collections
def rd(f):
    d={}
    for l in open(f):
        p=l.rstrip('\n').split(' ',5)
        if p[0] in('ok','refused','BREAK'): d[(p[1],p[2],p[3].split('=')[0],p[4])]=(p[0],p[5] if len(p)>5 else '')
    return d
a,b=rd(sys.argv[1]),rd(sys.argv[2])
c=collections.defaultdict(list)
for k,v in a.items():
    if v[0]=='ok' and k in b and b[k][0]=='refused':
        r=b[k][1]; r=r.split(':',1)[-1].split('(')[0][:90]
        c[(k[0].split('.')[0],k[2],k[0].split('.')[-1] ,r)].append(k[0].split('.')[1])
print(sum(map(len,c.values())),'right before, refused now')
g=collections.defaultdict(list)
for (p,l,t,r),m in c.items(): g[(p,l,r)]+= [f"{t}({len(m)})"]
for k,v in sorted(g.items(),key=lambda x:-sum(int(y[y.index('(')+1:-1]) for y in x[1])): print(sum(int(y[y.index('(')+1:-1]) for y in v),k,' '.join(v)[:300])
