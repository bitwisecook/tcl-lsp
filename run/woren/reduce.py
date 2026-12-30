"""Delete lines while a rename still breaks: SEED= N= [NINE=1] python3 reduce.py SERVER VERSIONS NAME WORD [LABEL]"""
import sys
a=sys.argv[1:];sys.argv=['x']
import gen,renlib as r
S,V,name,word=a[:4];lab=a[4] if len(a)>4 else 'free'
def bad(files):
    r.P['x']=(files,[word],False)
    return any(k=='BREAK' and l.startswith(lab) for k,_,l,_,_ in r.one(('x',V.split(','),S))[1])
files=r.P[name][0];assert bad(files)
L=[(f,l) for f,t in files.items() for l in t.split('\n')]
mk=lambda L:{f:'\n'.join(l for g,l in L if g==f)+'\n' for f in files}
n=8
while n:
    i=0
    while i<len(L):
        M=L[:i]+L[i+n:]
        if M and bad(mk(M)):L=M
        else:i+=n
    n//=2
for f,t in mk(L).items():print('---',f);print(t)
