import re,collections
S={}
for b in('p8u','p7h','v227'):
    t=''.join(open(f'/tmp/r/di-{b}-{i}.txt').read() for i in(0,1));print(b,re.findall(r'TOTAL.*',t))
    S[b]={(m[1],m[2]) for m in re.finditer(r'(?m)^BREAK (\S+) sum \S+ (\S+)',t)}
    S[b]={k for k,_ in S[b]}
sp=lambda s:' '.join(f'{k}({",".join(v)})' if len(v)<4 else k for k,v in sorted(((f,sorted(x.split("-",1)[0] for x in s if x.split("-",1)[1]==f)) for f in {x.split("-",1)[1] for x in s})))
print('p8u all:',sp(S['p8u']));print('NEW against v227:',sp(S['p8u']-S['v227']));print('NEW against 7:',sp(S['p8u']-S['p7h']));print('7 against v227 new:',sp(S['p7h']-S['v227']));print('gone since v227:',sp(S['v227']-S['p8u']))
