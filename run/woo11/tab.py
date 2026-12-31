import re,sys,collections
t=open(sys.argv[1]).read().split('\n')
F=[l.split()[1:2]+re.findall(r"\('(\w+)', \d+, [\"'](.*?)[\"']\)",l) for l in t if l.startswith('FALSE ') and '[' in l]
g=collections.defaultdict(lambda:[collections.Counter() for _ in range(4)]);plain=('body','words','-','late','eval','if','catch','ns','path','loop','uplevel')
for l in F:
    a,mk,ch,rt,i=l[0].split('.')
    for c in {x[0] for x in l[1:]}:
        q=g[a+' '+c];q[0][mk]+=1;q[1][ch]+=1;q[2][rt]+=1
        if rt in('body','words','-') :q[3][ch+'/'+rt]+=1
for k,q in g.items():print('##',k,sum(q[0].values()));[print('  ',dict(x.most_common(26))) for x in q]
print(t[-2][:600])
