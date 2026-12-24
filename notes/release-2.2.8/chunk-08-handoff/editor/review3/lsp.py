import subprocess,json,threading,queue,os,time
class L:
    def __init__(s,b,root=None,caps={}):
        s.p=subprocess.Popen([b],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
        s.r={};s.n=0;s.cv=threading.Condition();s.notes=[];s.cfg={}
        threading.Thread(target=s.rd,daemon=True).start()
        s.req('initialize',dict(processId=None,rootUri=root,capabilities=caps,workspaceFolders=[dict(uri=root,name='w')] if root else None))
        s.note('initialized',{})
    def rd(s):
        f=s.p.stdout
        while 1:
            n=0
            while 1:
                l=f.readline()
                if not l: return
                if l==b'\r\n': break
                if l.lower().startswith(b'content-length'): n=int(l.split(b':')[1])
            m=json.loads(f.read(n))
            if 'method' in m and 'id' in m:
                res=None
                if m['method']=='workspace/configuration': res=[s.cfg for _ in m['params']['items']]
                s.send(dict(jsonrpc='2.0',id=m['id'],result=res))
            elif 'id' in m:
                with s.cv: s.r[m['id']]=m; s.cv.notify_all()
            else: s.notes.append(m)
    lock=threading.Lock()
    def send(s,m):
        b=json.dumps(m).encode()
        with s.lock:
            s.p.stdin.write(b'Content-Length: %d\r\n\r\n'%len(b)+b); s.p.stdin.flush()
    def note(s,m,p): s.send(dict(jsonrpc='2.0',method=m,params=p))
    def areq(s,m,p):
        s.n+=1; s.send(dict(jsonrpc='2.0',id=s.n,method=m,params=p)); return s.n
    def wait(s,i,t=60):
        with s.cv:
            if not s.cv.wait_for(lambda:i in s.r,t): return 'TIMEOUT'
            m=s.r.pop(i); return m.get('result') if 'error' not in m else ('ERR',m['error'])
    def req(s,m,p,t=60): return s.wait(s.areq(m,p),t)
    def open(s,u,t,lang='tcl',v=1): s.note('textDocument/didOpen',dict(textDocument=dict(uri=u,languageId=lang,version=v,text=t)))
    def change(s,u,t,v): s.note('textDocument/didChange',dict(textDocument=dict(uri=u,version=v),contentChanges=[dict(text=t)]))
    def close(s,u): s.note('textDocument/didClose',dict(textDocument=dict(uri=u)))
def pos(t,o):
    b=t[:o]; l=b.count('\n'); c=b.rsplit('\n',1)[-1]
    return dict(line=l,character=len(c.encode('utf-16-le'))//2)
k=0
def comp(c,src,lang='tcl',want='length',t=60):
    global k; k+=1
    o=src.index('|'); t2=src[:o]+src[o+1:]
    u='file:///rv3/c%d.%s'%(k,'irul' if lang!='tcl' else 'tcl')
    c.open(u,t2,lang); t0=time.time()
    r=c.req('textDocument/completion',dict(textDocument=dict(uri=u),position=pos(t2,o)),t); dt=time.time()-t0
    c.close(u)
    if isinstance(r,(str,tuple)): return r,dt
    items=(r if isinstance(r,list) else (r or {}).get('items',[]))
    return want in [i['label'] for i in items],dt
