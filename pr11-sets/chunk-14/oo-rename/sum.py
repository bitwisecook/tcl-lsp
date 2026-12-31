import sys,glob,collections,elsegen as e
s=collections.defaultdict(list);t=collections.Counter()
for f in glob.glob(sys.argv[1]+'.*.txt'):
    for l in open(f):
        if l.startswith('TOTAL'): print(l.strip()[:150])
        if l.startswith('BREAK') or l.startswith('EXC'):
            w=l.split();p=w[1].split('.');s[p[0]+'.'+p[1]+' '+w[2]].append(p[2])
for k in sorted(s):
    g,i=k.split()[0].split('.');print(k,' '.join(sorted(set(s[k]))),'|',e.F[g][int(i.rstrip('g'))])
