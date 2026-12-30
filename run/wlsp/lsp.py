# lsp.py: a small language-server client. Text positions are UTF-16 offsets; the programs here are ASCII
import subprocess,json,threading,queue,os,time,re
class S:
    def __init__(s,b,root,opts=None):
        s.p=subprocess.Popen([os.path.expanduser('/tmp/steward-sets/bin/lsp-')+b],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,env={**os.environ,'XDG_CONFIG_HOME':os.path.expanduser('/tmp/steward-sets/run/noconf')});s.n=0;s.q={};s.notes=[];s.cv=threading.Condition();s.v={}
        threading.Thread(target=s.rd,daemon=True).start()
        u='file://'+root;s.root=root
        s.caps=s.rq('initialize',{'processId':None,'rootUri':u,'workspaceFolders':[{'uri':u,'name':'w'}],'initializationOptions':opts or {},'capabilities':{'workspace':{'workspaceEdit':{'documentChanges':True},'configuration':False},'textDocument':{'completion':{'completionItem':{}},'codeAction':{'codeActionLiteralSupport':{'codeActionKind':{'valueSet':['','quickfix','refactor']}},'resolveSupport':{'properties':['edit']}},'rename':{'prepareSupport':True}}}})
        s.nt('initialized',{})
    def rd(s):
        f=s.p.stdout
        while 1:
            n=0
            while 1:
                l=f.readline()
                if not l:
                    with s.cv:s.dead=1;s.cv.notify_all()
                    return
                l=l.strip()
                if not l:break
                if l.lower().startswith(b'content-length'):n=int(l.split(b':')[1])
            m=json.loads(f.read(n))
            if 'method' in m and 'id' in m:s.w({'jsonrpc':'2.0','id':m['id'],'result':[None]*len(m['params'].get('items',[])) if m['method']=='workspace/configuration' else None});continue
            with s.cv:
                if 'id' in m:s.q[m['id']]=m
                else:s.notes.append(m)
                s.cv.notify_all()
    dead=0
    def w(s,m):
        d=json.dumps(m).encode();s.p.stdin.write(b'Content-Length: %d\r\n\r\n'%len(d)+d);s.p.stdin.flush()
    def nt(s,m,p):s.w({'jsonrpc':'2.0','method':m,'params':p})
    def rq(s,m,p,t=60):
        s.n+=1;i=s.n;s.w({'jsonrpc':'2.0','id':i,'method':m,'params':p})
        with s.cv:
            if not s.cv.wait_for(lambda:i in s.q or s.dead,t):return {'timeout':m}
            if i not in s.q:return {'dead':m}
            r=s.q.pop(i)
        return r['result'] if 'result' in r else {'error':r['error'].get('message')}
    def u(s,f):return 'file://'+s.root+'/'+f
    def open(s,f,t):s.v[f]=1;s.nt('textDocument/didOpen',{'textDocument':{'uri':s.u(f),'languageId':'tcl','version':1,'text':t}})
    def change(s,f,t):s.v[f]+=1;s.nt('textDocument/didChange',{'textDocument':{'uri':s.u(f),'version':s.v[f]},'contentChanges':[{'text':t}]})
    def settle(s,f,t=30):
        u=s.u(f);v=s.v[f]
        with s.cv:return s.cv.wait_for(lambda:s.dead or any(n['method']=='textDocument/publishDiagnostics' and n['params']['uri']==u and n['params'].get('version') in (v,None) for n in s.notes),t)
    def close(s):
        s.p.kill();s.p.wait()
def pos(t,o):
    a=t[:o];return {'line':a.count('\n'),'character':len(a)-a.rfind('\n')-1}
def off(t,p):
    L=t.split('\n');return sum(len(x)+1 for x in L[:p['line']])+p['character']
def apply(T,e,s):
    """T: file->text; e: a workspace edit; gives the new texts"""
    T=dict(T);C={}
    for u,x in (e.get('changes') or {}).items():C.setdefault(u,[]).extend(x)
    for d in e.get('documentChanges') or []:
        if 'textDocument' in d:C.setdefault(d['textDocument']['uri'],[]).extend(d['edits'])
    for u,x in C.items():
        f=u.split(s.root+'/')[-1];t=T[f]
        for r in sorted(x,key=lambda r:(-off(t,r["range"]["start"]),-off(t,r["range"]["end"]))):t=t[:off(T[f],r['range']['start'])]+r['newText']+t[off(T[f],r['range']['end']):]
        T[f]=t
    return T
