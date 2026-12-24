from drv import *
import subprocess,time,collections
R='/home/user/tcl-lsp'
fs=subprocess.run(f"cd {R}; find samples tests rust editors -type f \\( -name '*.tcl' -o -name '*.tm' -o -name '*.irul' -o -name '*.irule' -o -name '*.test' -o -name '*.itcl' \\) -not -path '*/target/*' -not -path '*/node_modules/*'; find -L tmp/tcllib-2.0/modules tmp/tcl8.6.18/library tmp/tk8.6.18/library tmp/tcl9.0.5/library tmp/tcllib-2.0/apps -type f \\( -name '*.tcl' -o -name '*.tm' \\)",shell=True,capture_output=True,text=True).stdout.split()
print(len(fs))
A=S('../srv-rust');B=S('../srv3234')
P=[('string le','length'),('info ex','exists'),('dict ge','get'),('file dirn','dirname'),('array si','size'),('namespace ev','eval'),('clock fo','format'),('chan cl','close')]
out=collections.Counter();t0=time.time()
for f in fs:
    try:t=open(R+'/'+f,encoding='utf-8',newline='').read()
    except Exception as e: continue
    if len(t)>150000: out['big']+=1;continue
    ext=f.split('.')[-1]; lang='tcl-irule' if ext.startswith('irul') else 'tcl'
    if time.time()-t0>5000: print('TIMEOUT at',f);break
    body=t+'\n'+''.join('set zz%d [%s abc]\n'%(i,p) for i,(p,_) in enumerate(P))
    u='file:///tmp/zz/%s'%f
    res=[]
    for s in (A,B):
        s.open(u,body,lang);r=[]
        for p,w in P:
            try:
                m=s.req('textDocument/completion',dict(textDocument=dict(uri=u),position=pos(body,body.rindex('['+p+' abc]')+1+len(p))),120)
                m=m.get('result');it=m['items'] if isinstance(m,dict) else (m or [])
                r.append(any(x['label']==w for x in it))
            except queue.Empty: r.append('TO')
        s.close(u);res.append(r)
    for (p,w),a,b in zip(P,*res):
        out[(p,a,b)]+=1
        if a!=b: print(f,p,a,'->',b,flush=True)
print(out,time.time()-t0)
