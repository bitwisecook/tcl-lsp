import os,re
D='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p07_draft/unit_p07/'
for dp,_,fs in os.walk(D):
    for f in fs:
        if not f.endswith('.rs'): continue
        p=os.path.join(dp,f); lines=open(p).read().split('\n'); seen=set(); out=[]
        for l in lines:
            k=l.split(' //')[0].strip()
            if re.match(r'^use [^{]*;$',k) and not l.startswith(' '):
                if k in seen: continue
                seen.add(k)
            out.append(l)
        open(p,'w').write('\n'.join(out))
