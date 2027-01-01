"""dialect.py SERVER ROUNDS [COMMAND]: a dialect (or rebuild) command is cancelled while analyses run; is `references` ever answered again?
A document whose new dialect isn't published yet stays Pending if the handler is dropped there, and references/rename wait for it."""
import os,sys,json,subprocess,threading,queue,time,pathlib,tempfile,shutil,random,collections
SRV=sys.argv[1];N=int(sys.argv[2]);R=random.Random(3)
CM=os.environ.get('CM','setSessionDialectOverride,setDocumentDialectOverride,setDialect').split(',')
SRC=[p for p in sorted(pathlib.Path('/tmp/steward/tcllib-src/modules').rglob('*.tcl')) if 40000<p.stat().st_size<90000][:6]
def one(k,wait,cancel=True):
    W=pathlib.Path(tempfile.mkdtemp());P=subprocess.Popen([SRV],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,cwd='/tmp');q={};L=threading.Lock();n=[0]
    def w(m):
        b=json.dumps(dict(m,jsonrpc='2.0')).encode()
        with L:P.stdin.write(b'Content-Length: %d\r\n\r\n'%len(b)+b);P.stdin.flush()
    def rd():
        while True:
            c=0
            while (l:=P.stdout.readline()).strip():
                if l.lower().startswith(b'content-length'):c=int(l.split(b':')[1])
            if not l:return
            m=json.loads(P.stdout.read(c))
            if 'method' in m:
                if 'id' in m:w({'id':m['id'],'result':[{} for _ in m['params']['items']] if m['method']=='workspace/configuration' else None})
            elif m['id'] in q:q[m['id']].put(m)
    threading.Thread(target=rd,daemon=True).start()
    def send(me,p):n[0]+=1;i=n[0];q[i]=queue.Queue();w({'id':i,'method':me,'params':p});return i
    def get(i,t):
        try:return q[i].get(timeout=t)
        except queue.Empty:return None
    get(send('initialize',{'processId':None,'rootUri':W.as_uri(),'workspaceFolders':[{'uri':W.as_uri(),'name':'w'}],'capabilities':{'workspace':{'configuration':True}}}),30);w({'method':'initialized','params':{}})
    U=[]
    for p in SRC:
        t=p.read_text(errors='replace');f=W/p.name;f.write_text(t);U.append(f.as_uri());w({'method':'textDocument/didOpen','params':{'textDocument':{'uri':U[-1],'languageId':'tcl','version':1,'text':t}}})
    ref=lambda t:get(send('textDocument/references',{'textDocument':{'uri':U[0]},'position':{'line':40,'character':3},'context':{'includeDeclaration':True}}),t)
    if ref(100) is None:P.kill();shutil.rmtree(W);return 'references slow before'
    c=send('workspace/executeCommand',{'command':'tcl-lsp.'+CM[k%len(CM)],'arguments':{'setDocumentDialectOverride':[U[0],'tcl8.5'],'rebuildWorkspaceIndex':[]}.get(CM[k%len(CM)],['tcl8.5'])});time.sleep(wait)
    if cancel:w({'method':'$/cancelRequest','params':{'id':c}})
    r=get(c,60);a=time.time();x=ref(25);d=time.time()-a;h=get(send('textDocument/documentSymbol',{'textDocument':{'uri':U[0]}}),30)
    s=('command finished' if r and 'result' in r else 'command dropped' if r else 'no answer')+', references '+('answered' if x else 'NEVER')+(', symbols ok' if h else ', symbols NEVER')
    if not x:
        for u in U:w({'method':'textDocument/didChange','params':{'textDocument':{'uri':u,'version':2},'contentChanges':[{'range':{'start':{'line':0,'character':0},'end':{'line':0,'character':0}},'text':'\n'}]}})
        s+=', after an edit in every file '+('answered' if ref(60) else 'NEVER')
    P.kill();shutil.rmtree(W);print(f'{k} {CM[k%len(CM)]} wait {wait:.3f}: {s} ({d:.1f} s)',flush=True);return s
C=collections.Counter(one(k,R.choice([.001,.003,.01,.03,.06,.1,.2,.4])) for k in range(N));print(dict(C))
