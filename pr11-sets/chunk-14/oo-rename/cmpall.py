import sys,re
def rd(f):
    ok={};d={}
    for l in open(f):
        m=re.match(r'(ok|none|refused) (\S+) (\S+) (\S+) (\S+)',l)
        if m:
            k,n,w,lab,at=m.groups(); d[(n,w,lab.split('=')[0],at)]=k
            if k=='ok': ok.setdefault((n,w,lab.split('=')[0]),[]).append(at)
    return d,ok
a,oa=rd(sys.argv[1]); b,ob=rd(sys.argv[2]); done={k[0] for k in b}
print('no longer possible anywhere:')
for k in oa:
    if k[0] in done and k not in ob: print(' ',k,oa[k],{b.get(k+(x,)) for x in oa[k]})
print('places now none:')
import collections
da={k[0] for k in a}
c=[k for k in b if k[0] in da and b[k]=='none' and a.get(k)!='none']; print(len(c)); [print(' ',a.get(k),k) for k in c[:40]]
