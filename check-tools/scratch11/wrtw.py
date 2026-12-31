import ast,sys
d='/tmp/steward/run/wrt/';a,o,s=sys.argv[1:]
for V in('8.4','8.5','8.6','9.0','9.1'):
    for x in('vm','rs'):
        try:R={b:{ast.literal_eval(l)[0]:l for l in open(f'{d}out-{V}-{x}-{b}-{s}') if l.strip()} for b in(a,o)}
        except FileNotFoundError:continue
        w=sorted(set(R[a])-set(R[o]));print(V,x,a,len(R[a]),o,len(R[o]),'worse',w)
        for k in w[:4]:print('   ',R[a][k][:600].strip())
