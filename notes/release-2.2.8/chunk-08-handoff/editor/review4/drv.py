import subprocess,json,os,threading,queue,sys
class S:
    def __init__(s,b,root=None,opts=None):
        s.p=subprocess.Popen([b],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open(b.split('/')[-1]+'.err','a'))
        s.q=queue.Queue();s.n=0;s.notes=[];s.wl=threading.Lock()
        threading.Thread(target=s.rd,daemon=True).start()
        s.req('initialize',dict(processId=os.getpid(),rootUri=root,capabilities={},workspaceFolders=[dict(uri=root,name='r')] if root else None,initializationOptions=opts or {}))
        s.note('initialized',{})
    def w(s,m):
        b=json.dumps(m).encode()
        with s.wl: s.p.stdin.write(b'Content-Length: %d\r\n\r\n'%len(b)+b);s.p.stdin.flush()
    def rd(s):
        f=s.p.stdout
        while 1:
            n=0
            while 1:
                l=f.readline()
                if not l: s.q.put(None);return
                if l==b'\r\n':break
                if l.lower().startswith(b'content-length'):n=int(l.split(b':')[1])
            m=json.loads(f.read(n))
            if 'method' in m:
                if 'id' in m: s.w(dict(jsonrpc='2.0',id=m['id'],result=[None]*len(m['params'].get('items',[])) if m['method']=='workspace/configuration' else None))
                else:s.notes.append(m)
            else:s.q.put(m)
    def send(s,me,pa):
        s.n+=1;s.w(dict(jsonrpc='2.0',id=s.n,method=me,params=pa));return s.n
    def wait(s,i,t=60):
        while 1:
            m=s.q.get(timeout=t)
            if m is None: raise Exception('died')
            if m['id']==i:return m
    def req(s,me,pa,t=60): return s.wait(s.send(me,pa),t)
    def note(s,me,pa): s.w(dict(jsonrpc='2.0',method=me,params=pa))
    def open(s,u,t,l='tcl'): s.note('textDocument/didOpen',dict(textDocument=dict(uri=u,languageId=l,version=1,text=t)))
    def change(s,u,t,v): s.note('textDocument/didChange',dict(textDocument=dict(uri=u,version=v),contentChanges=[dict(text=t)]))
    def close(s,u): s.note('textDocument/didClose',dict(textDocument=dict(uri=u)))
    def kill(s): s.p.kill();s.p.wait()
def pos(t,off):
    p=t[:off];return dict(line=p.count('\n'),character=len(p[p.rfind('\n')+1:].encode('utf-16-le'))//2)
K=0
def comp(s,t,off=None,ext='tcl',lang='tcl',want='length'):
    """offer of `want` at off (default: after last 'string le')"""
    global K;K+=1
    u='file:///tmp/zz/f%d.%s'%(K,ext)
    if off is None: off=t.rindex('string le')+9
    s.open(u,t,lang)
    r=s.req('textDocument/completion',dict(textDocument=dict(uri=u),position=pos(t,off)))
    s.close(u)
    if 'error' in r:return 'ERR '+str(r['error'])
    r=r['result'];i=r['items'] if isinstance(r,dict) else (r or [])
    return any(x['label']==want for x in i)
