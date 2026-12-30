import sys,ast,difflib,collections
S={}
if len(sys.argv)>2:S={ast.literal_eval(l)[0] for l in open(sys.argv[2]).read().split('\n') if l}
for l in open(sys.argv[1]).read().split('\n'):
    if not l:continue
    k,w,g=ast.literal_eval(l)
    if k in S:continue
    d=[x for x in difflib.unified_diff(w[1].split('\n'),g[1].split('\n'),lineterm='',n=0) if x[0] in '+-' and x[:3] not in('+++','---')]
    print(k,[x[:80] for x in d[:4]])
