import sys,os
sys.path.insert(0,'/mnt/project-files/release-2.2.8/wname')
import gen,renlib as L
for n in dir(L):
    v=getattr(L,n)
    if isinstance(v,(list,dict)) and len(v)>=60:
        keep=[c for c in v if str(c[0] if not isinstance(v,dict) else c) in('n.0025','n.0054')]
        if isinstance(v,dict):
            for k in list(v):
                if k not in keep: del v[k]
        else: v[:]=keep
        if os.environ.get('SHOW'): print(n,*[(c[1] if not isinstance(v,dict) else v[c]) for c in keep],sep='\n')
L.main()
