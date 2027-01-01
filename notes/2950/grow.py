import re,sys,collections
def load(p):
    names={};cost=collections.Counter();incl=collections.Counter();cnt=collections.Counter();nxt=False;cur=None
    def nm(s):
        m=re.match(r'\((\d+)\)(?: (.*))?',s)
        if m[2]: names[m[1]]=m[2]
        return names[m[1]]
    for l in open(p,errors='replace'):
        if l.startswith('fn='): cur=nm(l[3:].strip())
        elif l.startswith('cfn='): c=nm(l[4:].strip())
        elif l.startswith('calls='): cnt[c]+=int(l[6:].split()[0]); nxt=True
        elif nxt: nxt=False; incl[c]+=int(l.split()[1])
        elif re.match(r'[+\-*\d]',l): 
            a=l.split(); cost[cur]+=int(a[1]) if len(a)>1 else 0
    return cost,cnt,incl
a,ac,ai=load(sys.argv[1]);b,bc,bi=load(sys.argv[2])
T=sum(b.values());print(sum(a.values())/1e6,T/1e6)
for f,c in sorted(((f,bc[f]) for f in bc if 'tcl_' in f and ac[f] and bc[f]/ac[f]>5.0 and bi[f]>T*.01),key=lambda x:-bi[x[0]])[:60]: print(f"{100*bi[f]/T:5.1f}% n{ac[f]}->{c} x{c/ac[f]:.1f} {f[:130]}")
