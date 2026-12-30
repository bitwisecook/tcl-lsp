# python3 srv.py BUILD LIMIT RUNS FILE... : open each file in the language server; hung = no answer to a later request, or no diagnostics, within LIMIT seconds
import subprocess,sys,json,threading,time,os
from concurrent.futures import ThreadPoolExecutor
B,L,N=sys.argv[1],float(sys.argv[2]),int(sys.argv[3]);F=sys.argv[4:]
def one(f):
    p=subprocess.Popen(['/home/user/bin/tcl-lsp-server-'+B],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
    ev={'init':threading.Event(),'diag':threading.Event(),'ans':threading.Event()};count=[None]
    def rd():
        try:
            while True:
                n=0
                while True:
                    h=p.stdout.readline()
                    if not h:return
                    if h.strip()==b'':break
                    if h.lower().startswith(b'content-length'):n=int(h.split(b':')[1])
                m=json.loads(p.stdout.read(n))
                if m.get('method') and 'id' in m:snd({'jsonrpc':'2.0','id':m['id'],'result':[{}]*len(m.get('params',{}).get('items',[])) if m['method']=='workspace/configuration' else None})
                elif m.get('id')==1:ev['init'].set()
                elif m.get('id')==2:ev['ans'].set()
                elif m.get('method')=='textDocument/publishDiagnostics' and m['params']['uri']==u:count[0]=len(m['params']['diagnostics']);ev['diag'].set()
        except Exception:pass
    def snd(m):
        b=json.dumps(m).encode()
        try:p.stdin.write(b'Content-Length: %d\r\n\r\n'%len(b)+b);p.stdin.flush()
        except Exception:pass
    u='file://'+os.path.abspath(f);threading.Thread(target=rd,daemon=True).start()
    snd({'jsonrpc':'2.0','id':1,'method':'initialize','params':{'processId':None,'rootUri':None,'capabilities':{'textDocument':{'publishDiagnostics':{}}}}})
    ok=ev['init'].wait(20);snd({'jsonrpc':'2.0','method':'initialized','params':{}})
    snd({'jsonrpc':'2.0','method':'textDocument/didOpen','params':{'textDocument':{'uri':u,'languageId':'tcl','version':1,'text':open(f).read()}}})
    t=time.time();d=ev['diag'].wait(L)
    snd({'jsonrpc':'2.0','id':2,'method':'textDocument/codeAction','params':{'textDocument':{'uri':u},'range':{'start':{'line':0,'character':0},'end':{'line':200,'character':0}},'context':{'diagnostics':[]}}})
    a=ev['ans'].wait(L);p.kill();p.wait();return ok,d,a
for f in F:
    with ThreadPoolExecutor(3) as e:r=list(e.map(lambda _:one(f),range(N)))
    print(os.path.basename(f),B,'runs',N,'no init',sum(not x[0] for x in r),'no diagnostics',sum(not x[1] for x in r),'no answer',sum(not x[2] for x in r),flush=True)
