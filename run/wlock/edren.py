"""edren.py SERVER ROUNDS: all of Tcllib as one folder; `peekr` (struct/stack_oo.tcl) is renamed while files are edited, closed or changed on disk.
Every returned place must hold `peekr` in the text the client has; a place that is right only for the text before the last edit counts as RACE if that edit was sent < 0.5 s before the answer, else as OLD PLACES."""
import re,sys,json,subprocess,threading,queue,time,pathlib,shutil,random,collections,os
SRV=sys.argv[1];N=int(sys.argv[2]);R=random.Random(int(os.environ.get('SEED','1')));W=pathlib.Path(f'/tmp/r/edren-{os.getpid()}');shutil.copytree('/tmp/steward/tcllib-src/modules',W)
P=subprocess.Popen([SRV],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open(f'/tmp/r/edren-{os.getpid()}.err','w'),cwd='/tmp');q={};L=threading.Lock();n=[0];NAME=os.environ.get('NAME','peekr')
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
        elif m['id'] in q:q[m['id']].put((time.time(),m))
threading.Thread(target=rd,daemon=True).start()
def send(me,p):n[0]+=1;i=n[0];q[i]=queue.Queue();w({'id':i,'method':me,'params':p});return i
def get(i,t):
    try:return q[i].get(timeout=t)
    except queue.Empty:return None
get(send('initialize',{'processId':None,'rootUri':W.as_uri(),'workspaceFolders':[{'uri':W.as_uri(),'name':'w'}],'capabilities':{'workspace':{'configuration':True,'workspaceEdit':{'documentChanges':True}}}}),60);w({'method':'initialized','params':{}})
T={};V={};D={};M=W/os.environ.get('FILE','struct/stack_oo.tcl');KW=os.environ.get('KW','method');users=[p for p in sorted(W.rglob('*')) if p.is_file() and p.suffix in('.tcl','.testsuite','.test') and NAME.encode() in p.read_bytes()];others=[W/'struct/queue_oo.tcl',W/'struct/list.tcl',W/'struct/stack_tcl.tcl']
read=lambda p:p.read_bytes().decode('utf-8','replace')
def opn(p):T[p]=read(p);V[p]=1;w({'method':'textDocument/didOpen','params':{'textDocument':{'uri':p.as_uri(),'languageId':'tcl','version':1,'text':T[p]}}})
def ins(p,line,s):
    l=T[p].split('\n');before=T[p];T[p]='\n'.join(l[:line]+[s]+l[line:]);V[p]+=1
    w({'method':'textDocument/didChange','params':{'textDocument':{'uri':p.as_uri(),'version':V[p]},'contentChanges':[{'range':{'start':{'line':line,'character':0},'end':{'line':line,'character':0}},'text':s+'\n'}]}});return before
def place():
    for i,l in enumerate(T[M].split('\n')):
        if re.match(r'\s*'+KW+r'\s+\S*'+re.escape(NAME)+r'\s',l):return {'line':i,'character':l.index(NAME,l.index(KW)+len(KW))+1}
def flat(r):
    o={}
    for u,es in ((r or {}).get('changes') or {}).items():o.setdefault(u,[]).extend(es)
    for d in (r or {}).get('documentChanges') or []:o.setdefault(d['textDocument']['uri'],[]).extend(d['edits'])
    return o
def right(t,es):
    l=t.split('\n')
    for e in es:
        a,b=e['range']['start'],e['range']['end']
        if a['line']!=b['line'] or a['line']>=len(l) or NAME not in l[a['line']].encode('utf-16-le')[2*a['character']:2*b['character']].decode('utf-16-le'):return False
    return True
opn(M);print('users of',NAME,[str(u.relative_to(W)) for u in users]);OP=[u for u in users if u!=M][:2]+others[:1]
for p in OP:opn(p)
if os.environ.get('FIND'):
    txt={p:read(p) for p in W.rglob('*.tcl')};words=collections.defaultdict(set)
    for p,t in txt.items():
        for x in set(re.findall(r'[\w:]+',t)):words[x.split('::')[-1]].add(p)
    cd=[(len(words[m[2]]),p,m[1],m[2]) for p,t in txt.items() for m in re.finditer(r'^\s*(proc|method)\s+(?:[\w:]*::)?(\w{6,})\s',t,re.M) if 3<=len(words[m[2]])<=9];R.shuffle(cd)
    for c,p,KW,NAME in cd[:N]:
        M=p;opn(M) if M not in T else None;pl=place()
        if not pl:continue
        a=time.time();r=get(send('textDocument/rename',{'textDocument':{'uri':M.as_uri()},'position':pl,'newName':'zzlook'}),300);z=flat(r[1].get('result')) if r else {}
        print(p.relative_to(W),KW,NAME,c,f'{time.time()-a:.1f} s',{k.rsplit('/',1)[1]:len(v) for k,v in z.items()} or (r and r[1].get('error',{}).get('message','')[:70]),flush=True)
    P.kill();shutil.rmtree(W);raise SystemExit
a=time.time();r=get(send('textDocument/references',{'textDocument':{'uri':M.as_uri()},'position':place(),'context':{'includeDeclaration':True}}),600);print('first references',f'{time.time()-a:.1f} s',len((r and r[1].get('result')) or []),flush=True)
def ren():return send('textDocument/rename',{'textDocument':{'uri':M.as_uri()},'position':place(),'newName':'zzlook'})
a=time.time();r=get(ren(),600);base=time.time()-a;print('rename alone',f'{base:.1f} s',str({k.rsplit("/",1)[1]:len(v) for k,v in flat(r[1].get('result')).items()} if r and r[1].get('result') else r)[:300],flush=True)
a=time.time();get(ren(),600);base=time.time()-a;print('again',f'{base:.1f} s')
C=collections.Counter()
for k in range(N):
    KS=os.environ.get('KINDS','requested,user,unrelated,burst,disk,cancel,close,place').split(',');kind=KS[k%len(KS)];wait=R.random()*min(base,8)*.95;prev={};sent=0
    i=ren();time.sleep(wait)
    if kind=='requested':prev[M]=ins(M,0,'# above')
    elif kind=='user':p=OP[0];prev[p]=ins(p,0,'# above')
    elif kind=='unrelated':p=OP[-1];prev[p]=ins(p,3,'# x')
    elif kind=='burst':
        for z in range(12):p=R.choice(OP);b=ins(p,0,f'# b{z}');prev.setdefault(p,b);time.sleep(.05)
    elif kind=='disk':
        p=(users[-1] if users[-1] not in OP+[M] else others[1]);prev[p]=read(p);p.write_bytes(('# disk\n'+read(p)).encode());os.environ.get('QUIET') or w({'method':'workspace/didChangeWatchedFiles','params':{'changes':[{'uri':p.as_uri(),'type':2}]}})
    elif kind=='cancel':w({'method':'$/cancelRequest','params':{'id':i}})
    elif kind=='close':p=OP[1];prev[p]=ins(p,0,'# unsaved');T.pop(p);w({'method':'textDocument/didClose','params':{'textDocument':{'uri':p.as_uri()}}})
    elif kind=='place':prev[M]=ins(M,place()['line'],'    # just above the method')
    sent=time.time();g=get(i,400)
    if g is None:print(k,kind,'NO ANSWER in 400 s',flush=True);C[kind,'NO ANSWER']+=1;continue
    at,m=g;res=m.get('result')
    if at<sent:C[kind,'answered before the edit']+=1;(opn(OP[1]) if kind=='close' else None);time.sleep(1);continue
    if 'error' in m:s='refused '+str(m['error']['code'])
    elif not res:s='null'
    else:
        bad=[u for u,es in flat(res).items() if not right(T.get(pathlib.Path(u[7:])) or read(pathlib.Path(u[7:])),es)]
        s='right' if not bad else 'RACE' if at-sent<.5 and all(right(prev.get(pathlib.Path(u[7:]),''),flat(res)[u]) for u in bad) else 'OLD PLACES '+str([u.rsplit('/',1)[1] for u in bad])
        s+=f' ({sum(map(len,flat(res).values()))} places in {len(flat(res))} files)'
    if kind=='close':opn(OP[1])
    C[kind,s]+=1;print(k,kind,f'after {wait:.1f} s, answer {at-sent:.1f} s later:',s,(m.get('error') or {}).get('message','')[:110],flush=True)
for a,b in sorted(C.items()):print(' ',b,*a)
P.kill();shutil.rmtree(W)
