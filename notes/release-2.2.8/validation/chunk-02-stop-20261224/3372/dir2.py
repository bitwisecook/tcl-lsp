import sys
from gen import *
sh=sys.argv[2] if len(sys.argv)>2 else '8.6'
bs=sys.argv[3] if len(sys.argv)>3 else 'HB'
ps=[l.rstrip('\n') for l in open(sys.argv[1]) if l.strip() and l[0]!='#']
srcs=[]
for i,b in enumerate(ps):
    if b.startswith('TOP '): t=b[4:].replace('@','').replace(' ;; ','\n')+'\n'
    else: t='set g 1\nproc p {} {'+b.replace(' ;; ','\n   ')+'}\nputs [catch {p} R]\nputs $R\n'
    srcs.append((i,t))
ref,R=compare(srcs,'d'+os.path.basename(sys.argv[1])[:-4]+sh,sh,bs)
for i,b in enumerate(ps):
    ok={x:R[x][i][0]==ref[i] for x in bs}
    if not ok['H']: print(('REGR ' if ok.get('B') else 'both '),i,b,'\n   ref',repr(ref[i]),*[f'\n   {x} {R[x][i][0]!r}' for x in bs]);print('   Hsrc',(R["H"][i][1] or "NO OUTPUT")[:80])
print('n',len(ps),{b:sum(R[b][i][0]==ref[i] for i in range(len(ps))) for b in bs})
