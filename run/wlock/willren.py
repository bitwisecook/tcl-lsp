"""willren.py SERVER ROUNDS: workspace/willRenameFiles while closed files that `source` the file change on disk, appear or vanish and the editor reports it.
Every edit must cover `lib.tcl` in the text that is on the disk at the answer, in every file that has it."""
import sys,json,subprocess,threading,queue,time,pathlib,random,collections,tempfile,shutil
W=pathlib.Path(tempfile.mkdtemp(prefix='willren-'));R=random.Random(1);N=int(sys.argv[2]);F=600
(W/'lib.tcl').write_text('proc work {} {return 1}\n')
body=''.join(f'proc p{j} {{a b}} {{ if {{$a > {j}}} {{ return [expr {{$a+$b}}] }}; work }}\n' for j in range(30))
def text(k):return '# x\n'*k+'source lib.tcl\n'+body
for i in range(F):(W/f'u{i}.tcl').write_text(text(0))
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
def send(me,p):
    global n;n+=1;Q[n]=queue.Queue();w({'id':n,'method':me,'params':p});return n
def note(p,t):w({'method':'workspace/didChangeWatchedFiles','params':{'changes':[{'uri':p.as_uri(),'type':t}]}})
send('initialize',{'processId':None,'rootUri':W.as_uri(),'workspaceFolders':[{'uri':W.as_uri(),'name':'w'}],'capabilities':{'workspace':{'configuration':True}}});Q[1].get(timeout=60);w({'method':'initialized','params':{}})
def ask():return send('workspace/willRenameFiles',{'files':[{'oldUri':(W/'lib.tcl').as_uri(),'newUri':(W/'moved.tcl').as_uri()}]})
i=ask();Q[i].get(timeout=300);a=time.time();i=ask();z=Q[i].get(timeout=300)[1];base=time.time()-a
print('files',len(z['result']['documentChanges']),f'alone {base*1000:.0f} ms');C=collections.Counter()
B=int(__import__('os').environ.get('BATCH','0'))
for k in range(N):
    if B:break
    kind=('change','create','delete')[k%3];i=ask();time.sleep(R.random()*base)
    p=W/(f'u{R.randrange(F)}.tcl' if kind=='change' else f'new.tcl')
    if kind=='delete':p.unlink();note(p,3)
    else:
        new=text(k+1);p.write_text(new);note(p,1 if kind=='create' else 2)
    t=time.time()
    at,m=Q[i].get(timeout=120)
    if at<t:C[kind,'answered first']+=1
    elif 'error' in m:C[kind,'refused '+m['error']['message'][:50]]+=1
    else:
        bad=[];seen=set()
        for d in m['result']['documentChanges']:
            q=pathlib.Path(d['textDocument']['uri'][7:]);seen.add(q)
            l=q.read_text().split('\n') if q.exists() else []
            for e in d['edits']:
                s,x=e['range']['start'],e['range']['end']
                if s['line']>=len(l) or l[s['line']][s['character']:x['character']]!='lib.tcl':bad.append(q.name)
        bad+=[f.name for f in W.glob('*.tcl') if f not in seen and f.name!='lib.tcl']
        C[kind,'WRONG' if bad else 'right']+=1
        if bad:print(k,kind,f'answer {(at-t)*1000:.1f} ms after the change',bad[:3])
    time.sleep(.3)
def check(m):
    bad=[];seen=set()
    for d in m['result']['documentChanges']:
        q=pathlib.Path(d['textDocument']['uri'][7:]);seen.add(q);l=q.read_text().split('\n') if q.exists() else []
        for e in d['edits']:
            s,x=e['range']['start'],e['range']['end']
            if s['line']>=len(l) or l[s['line']][s['character']:x['character']]!='lib.tcl':bad.append(q.name)
    return bad,[f.name for f in W.glob('*.tcl') if f not in seen and f.name!='lib.tcl']
for k in range(N if B else 0):  # BATCH files created and reported in one message, then asked at once and again
    fs=[W/f'b{k}_{j}.tcl' for j in range(B)]
    for f in fs:f.write_text(text(k))
    t=time.time();w({'method':'workspace/didChangeWatchedFiles','params':{'changes':[{'uri':f.as_uri(),'type':1} for f in fs]}})
    for _ in range(40):
        a=time.time();at,m=Q[ask()].get(timeout=120)
        if 'error' in m:print(k,f'asked {a-t:.2f} s after, answered {at-t:.2f}: refused');continue
        bad,miss=check(m);print(k,f'asked {a-t:.2f} s after the report, answered {at-t:.2f}: wrong places {len(bad)}, files left out {len(miss)}',flush=True)
        if not miss:break
    for f in fs:f.unlink()
    w({'method':'workspace/didChangeWatchedFiles','params':{'changes':[{'uri':f.as_uri(),'type':3} for f in fs]}});time.sleep(3)
for a,b in sorted(C.items()):print(' ',b,*a)
P.kill();shutil.rmtree(W)
