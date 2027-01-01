"""boom.py SERVER : a panic in a handler, and one inside a database write while analyses run (needs inject.py's build); what does the server do after it?"""
import json,subprocess,sys,threading,time,tempfile,pathlib,os,queue
def go(cmd):
    W=pathlib.Path(tempfile.mkdtemp());P=subprocess.Popen([sys.argv[1]],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open(W/'err','w'),env=dict(os.environ,XDG_CACHE_HOME=str(W)))
    L=threading.Lock();A={};n=[0]
    def w(o):
        b=json.dumps(dict(o,jsonrpc='2.0')).encode()
        with L:
            P.stdin.write(b'Content-Length: %d\r\n\r\n'%len(b)+b);P.stdin.flush()
    def rd():
        while 1:
            k=0
            while (l:=P.stdout.readline()) not in(b'\r\n',b''):
                if l.lower().startswith(b'content-length'):k=int(l.split(b':')[1])
            if l==b'':return
            m=json.loads(P.stdout.read(k))
            if 'method' in m and 'id' in m:w({'id':m['id'],'result':[None]*len(m['params']['items']) if m['method']=='workspace/configuration' else None})
            elif 'id' in m:A[m['id']].put(m)
    threading.Thread(target=rd,daemon=True).start()
    def ask(me,pa,t=60):
        n[0]+=1;i=n[0];A[i]=queue.Queue();w({'id':i,'method':me,'params':pa})
        b=time.time()
        while time.time()-b<t:
            try:return A[i].get(timeout=.2)
            except queue.Empty:
                if P.poll() is not None:return f'exited {P.returncode}'
        return 'NO ANSWER'
    ask('initialize',{'processId':None,'rootUri':None,'capabilities':{'workspace':{'configuration':True}}});w({'method':'initialized','params':{}})
    for k in range(6):w({'method':'textDocument/didOpen','params':{'textDocument':{'uri':f'file:///t/a{k}.tcl','languageId':'tcl','version':1,'text':'proc p%d {a} {set b $a; return $b}\n'%k+'set x [p%d 1]\n'%k*3000}}})
    time.sleep(.5)
    try:
        r=ask('workspace/executeCommand',{'command':cmd,'arguments':[]});print(cmd,'->',str(r)[:150])
        w({'method':'textDocument/didChange','params':{'textDocument':{'uri':'file:///t/a0.tcl','version':2},'contentChanges':[{'text':'proc q {} {}\nq 1\n'}]}})
        print('  symbols after it:',str(ask('textDocument/documentSymbol',{'textDocument':{'uri':'file:///t/a0.tcl'}}))[:150]);print('  shutdown:',str(ask('shutdown',None))[:100]);w({'method':'exit'})
    except (BrokenPipeError,OSError) as e:print('  pipe closed:',e)
    try:print('  exit code',P.wait(20))
    except subprocess.TimeoutExpired:print('  STILL RUNNING after 20 s');P.kill()
    print('  stderr:',' | '.join(l for l in open(W/'err').read().splitlines() if 'panick' in l or 'boom' in l)[:300])
for c in('boom.handler','boom.write'):go(c)
