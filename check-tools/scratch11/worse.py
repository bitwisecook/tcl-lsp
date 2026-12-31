import sys,ast
d='/tmp/steward/run/wrt/'
for V in sys.argv[1:]:
    for x in('vm','rs'):
        try:R={b:{ast.literal_eval(l)[0]:l for l in open(f'{d}out-{V}-{x}-{b}-7of24') if l.strip()} for b in('p2','rt12','b3442')}
        except FileNotFoundError:continue
        for o in('rt12','b3442'):
            w=sorted(set(R['p2'])-set(R[o]));print(V,x,'p2 worse than',o,len(w),w)
            for k in w[:4]:print('   ',R['p2'][k][:700].strip())
