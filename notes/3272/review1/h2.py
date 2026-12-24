from h import *
def fast(t):
    src,v=t; k=hashlib.md5((src+v).encode()).hexdigest()[:12]
    o=tcl(v,src,k+'o'); f=D+k+'o.tcl'
    if 'TO' in o: return None
    rc,s=opt('k6',v,f); n=tcl(v,s,k+'n')
    r=None
    if n!=o:
        rc,s2=opt('j1',v,f); p=tcl(v,s2,k+'p')
        r=('WORSE' if p==o else 'SAME' if p==n else 'BOTH-DIFFER',src,v,o,n,p,s,s2)
        rc,s3=opt('v227',v,f); r+=(tcl(v,s3,k+'q'),)
    return (o[0]!=0,s.strip()!=src.strip(),r)
def sweep(progs):
    progs=list(dict.fromkeys(progs)); n=e=c=t=0; bad=[]
    with ThreadPoolExecutor(6) as ex:
        for x in ex.map(fast,progs):
            if x is None: t+=1; continue
            n+=1; e+=x[0]; c+=x[1]
            if x[2]: bad.append(x[2])
    print('ran',n,'timeouts',t,'orig nonzero exit',e,'rewritten',c,'bad',len(bad)); return bad
