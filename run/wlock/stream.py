"""stream.py SERVER COPIES: renames and moved files in COPIES of Tcllib's modules, alone (time) and while closed files change on disk and are reported all the time.
An answer must fit the text on the disk, a refusal must come in bounded time, and a rename afterwards must work."""
import sys,json,subprocess,threading,queue,time,pathlib,random,tempfile,shutil,statistics,os
SRC=pathlib.Path(os.environ.get('SRC','/tmp/steward/tcllib-src/modules'));W=pathlib.Path(tempfile.mkdtemp(prefix='stream-'));K=int(sys.argv[2])
for k in range(K):
    for f in SRC.rglob('*.tcl'):
        d=W/f'c{k}'/f.relative_to(SRC);d.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(f,d)
U=W/'use';U.mkdir();lib='proc zqwork {a} {return $a}\n';(U/'lib.tcl').write_text(lib)
def text(k):return '# x\n'*k+'source lib.tcl\nzqwork 1\n'
for i in range(20):(U/f'u{i}.tcl').write_text(text(0))
(U/'other.tcl').write_text('set q 0\n')
P=subprocess.Popen([sys.argv[1]],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL);Q={};L=threading.Lock();n=0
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
        else:Q[m['id']].put((time.time(),m))
threading.Thread(target=rd,daemon=True).start()
def req(me,p,T=300):
    global n;n+=1;i=n;Q[i]=queue.Queue();a=time.time();w({'id':i,'method':me,'params':p});t,m=Q[i].get(timeout=T);return t-a,m
req('initialize',{'processId':None,'rootUri':W.as_uri(),'workspaceFolders':[{'uri':W.as_uri(),'name':'w'}],'capabilities':{'workspace':{'configuration':True}}});w({'method':'initialized','params':{}})
L0=(U/'lib.tcl').as_uri();w({'method':'textDocument/didOpen','params':{'textDocument':{'uri':L0,'languageId':'tcl','version':1,'text':lib}}})
def rename():return req('textDocument/rename',{'textDocument':{'uri':L0},'position':{'line':0,'character':6},'newName':'zqother'})
def move():return req('workspace/willRenameFiles',{'files':[{'oldUri':L0,'newUri':(U/'moved.tcl').as_uri()}]})
HIST=[(0,text(0))]
def judge(m,word,at=None):
    at=at or time.time()
    if 'error' in m:return 'refused: '+m['error']['message'][:60]
    r=m['result'] or {};E={d['textDocument']['uri']:d['edits'] for d in r.get('documentChanges') or []} or r.get('changes') or {}
    if len(E)<20:return f'only {len(E)} files'
    for u,es in E.items():
        near=[pathlib.Path(u[7:]).read_text()]
        if u.endswith('/u3.tcl'):
            i=max(i for i,h in enumerate(HIST) if h[0]<=at);near=[h[1] for j,h in enumerate(HIST) if j==i or i>j and HIST[j+1][0]>at-.05]
        if not any(fits(x.split('\n'),es,word) for x in near):return 'WRONG PLACE'
    return 'right'
def fits(l,es,word):
        for e in es:
            s,x=e['range']['start'],e['range']['end']
            if s['line']>=len(l) or l[s['line']][s['character']:x['character']]!=word:return False
        return True
t,m=rename();print('files',sum(1 for _ in W.rglob('*.tcl')),f'first rename with the scan {t:.1f} s',judge(m,'zqwork'),flush=True)
time.sleep(5)
for name,f,word in(('rename',rename,'zqwork'),('move',move,'lib.tcl')):
    a=[f() for _ in range(9)];print(f'{name} alone: median {statistics.median(x[0] for x in a)*1000:.0f} ms, longest {max(x[0] for x in a)*1000:.0f}',{judge(x[1],word) for x in a},flush=True)
if os.environ.get('ALONE'):P.kill();shutil.rmtree(W);raise SystemExit
for pace in(1,.2,.05):
  for what in('other','user'):
    stop=[0];k=[0]
    def churn():
        while not stop[0]:
            k[0]+=1;p=U/('other.tcl' if what=='other' else 'u3.tcl');new=f'set q {k[0]}\n' if what=='other' else text(1+k[0]%5)
            q=p.with_suffix('.tmp');q.write_text(new);q.replace(p);what=='user' and HIST.append((time.time(),new));w({'method':'workspace/didChangeWatchedFiles','params':{'changes':[{'uri':p.as_uri(),'type':2}]}});time.sleep(pace)
    th=threading.Thread(target=churn);th.start();time.sleep(.3)
    for name,f,word in(('rename',rename,'zqwork'),('move',move,'lib.tcl')):
        C={};T=[]
        for _ in range(6):
            t,m=f();r=judge(m,word,time.time());C[r]=C.get(r,0)+1;T.append(t)
        print(f'a change of "{what}" each {pace} s, {name}: {C} median {statistics.median(T):.2f} s, longest {max(T):.2f}',flush=True)
    stop[0]=1;th.join();time.sleep(.2)
    t,m=rename();print(f'   quiet again, {k[0]} changes: {t:.2f} s',judge(m,'zqwork'),flush=True)
P.kill();shutil.rmtree(W)
