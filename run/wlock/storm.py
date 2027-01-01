"""storm: a noisy editor session over many large files, then the same questions to this server and to a fresh one (#2546).
python3 storm.py SERVER SEED SECS   FILES=60 (open) MAX=90000 (bytes) PACE=.03 (mean pause) CANCEL=.4 PACK=.06 CONF=.03 END=compare|exit|kill ASK=200 SHOW=4
Edits are incremental, so a lost or misplaced one damages the text for good: semantic tokens, symbols and folding show it. END=exit: shutdown and exit in the middle; prints the seconds to the end and the exit code."""
import sys,os,json,subprocess,threading,queue,random,pathlib,shutil,time,collections,re
SRV,SEED,SECS=sys.argv[1],int(sys.argv[2]),float(sys.argv[3]);E=lambda k,d:type(d)(os.environ.get(k,d));R=random.Random(SEED)
W=pathlib.Path(f'/tmp/r/storm/{os.path.basename(SRV)}-{SEED}-{os.getpid()}');shutil.rmtree(W,ignore_errors=True);W.mkdir(parents=True);OPEN=set();DEFS={'disabledDiagnostics':[],'extraCommands':[]}
class S:
    def __init__(s,cfg):
        s.p=subprocess.Popen([SRV],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,cwd='/tmp');s.q={};s.id=0;s.cfg=cfg;s.err=[];s.dead=None;s.diag={};s.nd=0;s.logs=[];s.t0=time.time();s.L=threading.Lock();s.out=queue.Queue();s.t={}
        for f in(s.rd,s.re,s.wr):threading.Thread(target=f,daemon=True).start()
        r=s.req('initialize',{'processId':None,'rootUri':W.as_uri(),'workspaceFolders':[{'uri':W.as_uri(),'name':'w'}],'capabilities':{'workspace':{'configuration':True,'workspaceFolders':True,'didChangeWatchedFiles':{'dynamicRegistration':True},'didChangeConfiguration':{'dynamicRegistration':True}},'textDocument':{'rename':{'prepareSupport':True},'publishDiagnostics':{'versionSupport':True}}}});assert r and 'result' in r,(r,s.err[-5:]);s.note('initialized',{})
    def re(s):
        for l in s.p.stderr:s.err.append(l.decode(errors='replace').rstrip())
    def wr(s):
        while True:
            b=s.out.get()
            try:s.p.stdin.write(b);s.p.stdin.flush()
            except (OSError,ValueError):return
    def rd(s):
        while True:
            n=None
            while True:
                l=s.p.stdout.readline()
                if not l:
                    s.dead=time.time()
                    for x in list(s.q.values()):x.put(None)
                    return
                if not l.strip():break
                k,v=l.split(b':',1)
                if k.lower()==b'content-length':n=int(v)
            m=json.loads(s.p.stdout.read(n))
            if 'id' in m and 'method' in m:s.w({'jsonrpc':'2.0','id':m['id'],'result':[{'tclLsp':s.cfg}.get(i.get('section'),s.cfg) for i in m['params']['items']] if m['method']=='workspace/configuration' else None})
            elif m.get('method')=='textDocument/publishDiagnostics':s.nd+=1;s.diag[m['params']['uri']]=m['params']
            elif m.get('method') in('window/logMessage','window/showMessage'):s.logs.append((round(time.time()-s.t0,1),m['params']['message']))
            elif 'id' in m and m['id'] in s.q:s.q.pop(m['id']).put(m)
    def w(s,m):b=json.dumps(m).encode();s.out.put(b'Content-Length: %d\r\n\r\n'%len(b)+b)
    def note(s,m,p):s.w({'jsonrpc':'2.0','method':m,'params':p})
    def send(s,m,p):
        with s.L:s.id+=1;i=s.id
        q=queue.Queue();s.q[i]=q;s.w({'jsonrpc':'2.0','id':i,'method':m,'params':p});return i,q
    def req(s,m,p,t=90):
        try:return s.send(m,p)[1].get(timeout=t)
        except queue.Empty:return 'TIMEOUT'
    def cmd(s,c,*a,t=90):return s.req('workspace/executeCommand',{'command':'tcl-lsp.'+c,'arguments':list(a)},t)
src=sorted(p for p in pathlib.Path(os.environ.get('SRC','/tmp/steward/tcllib-src/modules')).rglob('*.tcl') if 2000<p.stat().st_size<E('MAX',90000) and p.name!='pkgIndex.tcl');R.shuffle(src);N=E('FILES',60);F=[];T={};V={}
for i,p in enumerate(src[:N+N//3]):
    f=W/f'd{i%6}'/f'{p.stem}{i}.tcl';f.parent.mkdir(exist_ok=True);t=p.read_bytes().decode('utf-8','replace').replace('\r\n','\n')
    if R.random()<.25:t+=f'\noo::class create C{i} {{\n method go {{a}} {{return $a}}\n}}\noo::class create K{i} {{superclass C{i-1}}}\n'
    if R.random()<.3 and F:t=f'source [file join [file dirname [info script]] .. {F[-1].parent.name} {F[-1].name}]\n'+t
    f.write_text(t);F.append(f);T[f]=t
PK=W/'.tcl-lsp'/'extensions.tclspec';PK.parent.mkdir()
def pack(n,d):PK.write_text(f'speclib churn 1.0 {{\n\ncommand ::churn::noop{d} {{\n    dialects tcl8.6+\n    arity 1\n}}\n\n}}\n# {n}\n')
pack(0,0);CF={};LAT=collections.defaultdict(list);C=collections.Counter()
def cfg():return {**CF,'optimiser':{'enabled':True},'diagnostics':{c:False for c in DEFS['disabledDiagnostics']},'extraCommands':DEFS['extraCommands'],**({'workspaceScan':{'persistIndex':True}} if os.environ.get('PERSIST') else {})}
s=S(cfg());t0=time.time();U=lambda f:f.as_uri();stop=[0]
H={}
def opn(z,f,t,v=1):
    if z is s:H[f]=[t]
    z.note('textDocument/didOpen',{'textDocument':{'uri':U(f),'languageId':'tcl','version':v,'text':t}})
def probe():
    while not stop[0] and not s.dead:
        a=time.time();r=s.cmd('getEffectiveConfig',t=120);LAT['probe'].append(time.time()-a)
        if r=='TIMEOUT':print('WEDGE: no answer to a probe in 120 s',flush=True);return
        time.sleep(.2)
threading.Thread(target=probe,daemon=True).start()
def u16(x):return len(x.encode('utf-16-le'))//2
def edit(f):
    t=T[f];ch=[]
    for _ in range(R.choice([1,1,1,2,3])):
        L=t.split('\n');l=R.randrange(len(L));k=R.random()
        if k<.5:c=len(L[l]);n=R.choice([' ;# é','\nset zq 1','\nproc zq%d {a} {return $a}'%R.randrange(99),' ','\nputs $nosuch%d'%R.randrange(9)]);e=(l,c)
        elif k<.8:c=R.randint(0,len(L[l]));e=(l,min(len(L[l]),c+R.randint(0,3)));n=R.choice(['x','','é','{','}','[',']','"','😀',' '])
        else:c=0;e=(min(len(L)-1,l+R.randint(1,3)),0);n=''
        a=sum(len(x)+1 for x in L[:l])+c;b=sum(len(x)+1 for x in L[:e[0]])+e[1];ch.append({'range':{'start':{'line':l,'character':u16(L[l][:c])},'end':{'line':e[0],'character':u16(L[e[0]][:e[1]])}},'text':n});t=t[:a]+n+t[b:]
    H[f].append(ch);V[f]+=1;T[f]=t;s.note('textDocument/didChange',{'textDocument':{'uri':U(f),'version':V[f]},'contentChanges':ch})
CMDS=os.environ.get('CMDS','rebuildWorkspaceIndex,setSessionDialectOverride,setDocumentDialectOverride,workspaceDiagnosticsIdle').split(',')
M=['semanticTokens/full','documentSymbol','hover','definition','references','rename','completion','foldingRange','codeLens','diagnostic','documentHighlight','inlayHint','codeAction','signatureHelp']
def params(m,f,R=R):
    L=T[f].split('\n');l=R.randrange(len(L));ws=[x.start() for x in re.finditer(r'\w+',L[l])] or [0];c=u16(L[l][:R.choice(ws)]);p={'textDocument':{'uri':U(f)}}
    if m in('hover','definition','references','rename','completion','documentHighlight','signatureHelp'):p['position']={'line':l,'character':c}
    if m=='references':p['context']={'includeDeclaration':True}
    if m=='rename':p['newName']='zzz9'
    if m in('inlayHint','codeAction'):p['range']={'start':{'line':l,'character':0},'end':{'line':min(len(L)-1,l+20),'character':0}}
    if m=='codeAction':p['context']={'diagnostics':[]}
    return p
M=os.environ.get('METH',','.join(M)).split(',');P=[];lost=0
def check(w=0):
    global P,lost;K=[]
    for i,q,m,a,x in P:
        try:r=q.get_nowait();LAT[m+('!' if x else '')].append(time.time()-a);C['answers']+=1;C['errors']+=bool(r and 'error' in r and r['error']['code'] not in(-32800,-32801))
        except queue.Empty:
            if time.time()-a>E('THR',400):lost+=1;print('LOST',m,x,f'{time.time()-a:.0f} s',flush=True)
            else:K.append((i,q,m,a,x))
    P=K
for f in F[:N]:OPEN.add(f);V[f]=1;opn(s,f,T[f])
n=0
def notify(f,k):s.note('workspace/didChangeWatchedFiles',{'changes':[{'uri':f.as_uri(),'type':k}]})
end=time.time()+SECS
while time.time()<end and not s.dead:
    n+=1;k=R.random();f=R.choice(F);PP,CP=E('PACK',.06),E('CONF',.03)
    if k<PP:
        if PK.exists() and R.random()<.25:PK.unlink();notify(PK,3)
        else:x=PK.exists();pack(n,R.randrange(3));notify(PK,2 if x else 1)
        C['pack']+=1
    elif k<PP+CP:
        DEFS['disabledDiagnostics']=R.sample(['W210','W104','H300','W100'],R.randint(0,2));DEFS['extraCommands']=R.sample(['foo','bar'],1);s.cfg=cfg();s.note('workspace/didChangeConfiguration',{'settings':{}});C['conf']+=1
    elif k<PP+CP+E('CMD',.03):
        c=R.choice(CMDS);a={'setSessionDialectOverride':[R.choice(['tcl8.6','tcl9.0',None])],'setDocumentDialectOverride':[U(f),R.choice(['tcl8.6',None])]}.get(c,[]);x=R.random()<E('CCMD',.5) and not(os.environ.get('NODIA') and 'Dialect' in c)
        i,q=s.send('workspace/executeCommand',{'command':'tcl-lsp.'+c,'arguments':a});P.append((i,q,c,time.time(),x))
        if x:time.sleep(R.choice([0,.01,.1]));s.note('$/cancelRequest',{'id':i})
        C['command']+=1
    elif k<PP+CP+E('CMD',.03)+.03 and f not in OPEN:
        T[f]+=f'\nproc onDisk{n} {{}} {{}}\n';f.write_text(T[f]);notify(f,2);C['disk']+=1
    elif f not in OPEN:OPEN.add(f);V[f]=1;T[f]+=R.choice(['','\nset reopened 1\n']);opn(s,f,T[f]);C['open']+=1
    elif k<PP+CP+E('CMD',.03)+.11:f.write_text(T[f]);s.note('textDocument/didSave',{'textDocument':{'uri':U(f)}});notify(f,2);s.note('textDocument/didClose',{'textDocument':{'uri':U(f)}});OPEN.discard(f);C['close']+=1
    elif k<PP+CP+E('CMD',.03)+.13:T[f]=f.read_text();s.note('textDocument/didClose',{'textDocument':{'uri':U(f)}});OPEN.discard(f);C['dropclose']+=1
    elif k<.55:
        for _ in range(R.choice([1,1,4,12])):edit(f);C['edit']+=1
    else:
        for _ in range(R.randint(1,4)):
            m=R.choice(M);x=R.random()<E('CANCEL',.4);i,q=s.send('textDocument/'+m,params(m,f));P.append((i,q,m,time.time(),x))
            if x:
                if R.random()<.5:time.sleep(R.choice([0,.005,.03]))
                s.note('$/cancelRequest',{'id':i})
    time.sleep(E('PACE',.03)*2*R.random());check()
    while len(P)>80 and not s.dead and not lost:time.sleep(.05);check()
    if lost:break
print(f'{os.path.basename(SRV)} seed {SEED}: {n} steps',dict(C),'open',len(OPEN),flush=True)
q=lambda x:(sorted(x)[len(x)//2],sorted(x)[int(len(x)*.95)],max(x)) if x else (0,0,0)
def lat():print('  probe median/p95/max',*(f'{z:.2f}' for z in q(LAT['probe'])),'| requests',*(f'{z:.2f}' for z in q([y for k,v in LAT.items() if k!='probe' and k[-1]!='!' for y in v])),flush=True)
if os.environ.get('END')=='exit':
    for f in list(OPEN)[:20]:edit(f)
    pack('end',1);notify(PK,1);a=time.time();r=s.req('shutdown',None,30);b=time.time();s.note('exit',None)
    try:c=s.p.wait(40)
    except subprocess.TimeoutExpired:c='ALIVE after 40 s';s.p.kill()
    lat();print(f'  shutdown {b-a:.2f} s {"ok" if r and r!="TIMEOUT" else r}, exit {time.time()-b:.2f} s, code {c}');pan=[l for l in s.err if 'panic' in l.lower()];print('  panics',len(pan),pan[:2]);shutil.rmtree(W);raise SystemExit
e=time.time()+E('DRAIN',420)
while P and time.time()<e and not s.dead:time.sleep(.1);check()
stop[0]=1;lat();pan=[l for l in s.err if 'panic' in l.lower()];print('  panics',len(pan),pan[:3],'DEAD' if s.dead else '','unanswered',len(P),lost)
if (lost or P) and os.environ.get('HOLD') and not s.dead:
    u=lambda:sum(map(int,open(f'/proc/{s.p.pid}/stat').read().rsplit(')',1)[1].split()[11:13]));g=lambda n:subprocess.run(['gdb','-p',str(s.p.pid),'-batch','-ex','thread apply all bt 45'],capture_output=True,text=True,timeout=250).stdout
    open(os.environ['HOLD']+'.1','w').write(g(1));a=u();A0=time.time();time.sleep(20);print('  CPU used in 20 s:',(u()-a)/100,'answers now',[m for i,q,m,a,x in P if not q.empty()]);open(os.environ['HOLD']+'.2','w').write(g(2))
    json.dump(s.logs,open(os.environ['HOLD']+'.log','w'),indent=0)
    for m in M:
        f=R.choice(sorted(OPEN));a=time.time();r=s.req('textDocument/'+m,params(m,f),30);print('   ',m,f'{time.time()-a:.1f}',r if r in('TIMEOUT',None) else 'ok',flush=True)
if s.dead or lost or P:print('  stderr',s.err[-5:]);s.p.kill();raise SystemExit(1)
if os.environ.get('END')=='drain':s.p.kill();shutil.rmtree(W);raise SystemExit
CLEAN=not os.environ.get('RAW')
s.cmd('setSessionDialectOverride',None)
for f in sorted(OPEN):s.cmd('setDocumentDialectOverride',U(f),None)
if CLEAN:DEFS['disabledDiagnostics']=[];DEFS['extraCommands']=['foo'];s.cfg=cfg();s.note('workspace/didChangeConfiguration',{'settings':{}})
def rest(z):
    a=time.time();n=-1;q=a
    while time.time()-a<240 and not z.dead:
        if z.nd!=n:n=z.nd;q=time.time()
        elif time.time()-q>4 and (z.cmd('workspaceDiagnosticsIdle') or {}).get('result') and z.nd==n:break
        time.sleep(.2)
    else:print('  NO REST')
    return time.time()-a
a1=rest(s);z=S(cfg())
for f in sorted(OPEN):opn(z,f,T[f],V[f])
a2=rest(z);print(f'  at rest after {a1:.0f} s, fresh one {a2:.0f} s')
def norm(o):
    if isinstance(o,dict):return {k:norm(v) for k,v in sorted(o.items()) if k not in('version','resultId','data') and not(k in('insertText','newText') and isinstance(v,str) and '|' in v)}
    if isinstance(o,list):return sorted((norm(x) for x in o),key=lambda x:json.dumps(x,sort_keys=True)) if o and isinstance(o[0],dict) else [norm(x) for x in o]
    return o
bad=collections.Counter();shown=0;RR=random.Random(SEED+1);Q=[(m,f,params(m,f,RR)) for f in sorted(OPEN) for m in('semanticTokens/full','documentSymbol','foldingRange','diagnostic','codeLens')]+[(m,f,params(m,f,RR)) for m in('hover','definition','references','rename','completion','documentHighlight') for f in RR.choices(sorted(OPEN),k=E('ASK',200)//6)]
def ans(v,m,p):
    r=v.req('textDocument/'+m,p,150)
    if r in(None,'TIMEOUT'):return str(r)
    return norm(r['result']) if 'result' in r else 'error '+r['error']['message'][:200]
def differ(m,f,a,b):
    global shown
    bad[m]+=1;shown+=1
    if shown<=E('SHOW',4):
        A,B=json.dumps(a,sort_keys=True),json.dumps(b,sort_keys=True);i=next((i for i,(x,y) in enumerate(zip(A,B)) if x!=y),min(len(A),len(B)));print('  DIFF',m,f.name,'len',len(A),len(B),'\n     storm',A[max(0,i-80):i+160],'\n     fresh',B[max(0,i-80):i+160],flush=True)
for f in sorted(OPEN):
    g=lambda v:norm(v.diag.get(U(f),{}).get('diagnostics',[]))
    if g(s)!=g(z):differ('published',f,g(s),g(z));json.dump({'name':f.name,'history':H[f],'text':T[f],'storm':g(s),'fresh':g(z)},open(f'/tmp/log/diff-{os.path.basename(SRV)}-{SEED}-{f.stem}.json','w'))
for m,f,p in Q:
    a,b=ans(s,m,p),ans(z,m,p)
    if a!=b:time.sleep(1);a,b=ans(s,m,p),ans(z,m,p)
    if a!=b and m=='completion' and isinstance(a,dict) and isinstance(b,dict):  # of two procedures with one name, which is described depends on the order of opening
        g=lambda r:sorted({(x.get('label'),x.get('kind')) for x in r.get('items',[])},key=str);a,b=g(a),g(b)
    if a!=b:differ(m,f,a,b)
print('  RESULT',len(Q)+len(OPEN),'asked, different',sum(bad.values()),dict(bad))
s.p.kill();z.p.kill();shutil.rmtree(W)
