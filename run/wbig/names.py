"""Renames of 24 procedures and 6 methods all over Tcllib: python3 names.py BUILD OUT.json [SEED]   Eight common, eight middling and eight rare procedure names (by how often the word
stands in all files), chosen by SEED. One server; after a request with no answer in LIM s (default 400) or over 8 GB it is killed and started again. NAMES=a,b,c only these; CANCEL=name:seconds cancels that one. compare: python3 names.py cmp NEW.json OLD.json"""
import subprocess,sys,re,time,pathlib,os,json,random,collections,threading
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
if sys.argv[1]=='cmp':
    a,b=(json.load(open(x)) for x in sys.argv[2:4]);n=0
    for k in a:
        if k not in b:continue
        x,y=a[k],b[k];same=x['answer']==y['answer'];n+=not same;print('same   ' if same else 'DIFFERS',f"{k:52} words {x['words']:5}  new {x['s']:6.1f} s  old {y['s']:6.1f} s ",x['answer'][:150] if same else '\n     new '+x['answer'][:260]+'\n     old '+y['answer'][:260])
    print('TOTAL',len(a),'names,',n,'differ');raise SystemExit
b,OUT=sys.argv[1:3];LIM=int(os.environ.get('LIM','400'));root=pathlib.Path('/tmp/steward/tcllib-src').resolve();rnd=random.Random(int((sys.argv+['5'])[3]) if len(sys.argv)>3 else 5)
F=sorted(p for p in root.rglob('*.tcl') if '/modules/' in str(p));X={p:p.read_text(errors='replace') for p in F};W=collections.Counter(w for t in X.values() for w in re.findall(r'[A-Za-z_]\w*',t))
P=[(p,m[1],m.start(1)) for p in F for m in re.finditer(r'^\s*proc (?:[\w:]*::)?([A-Za-z_]\w*) ',X[p],re.M)];P=sorted(P,key=lambda x:(W[x[1]],str(x[0]),x[2]));k=len(P)//3
M=[(p,m[1],m.start(1)) for p in F for m in re.finditer(r'^\s*method ([a-z]\w*) ',X[p],re.M)]
S=[('common',*x) for x in rnd.sample(P[-300:],8)]+[('middle',*x) for x in rnd.sample(P[k:2*k],8)]+[('rare',*x) for x in rnd.sample(P[:k],8)]+[('method',*x) for x in rnd.sample(M,6)]
ON=os.environ.get('NAMES','').split(',');S=[x for x in S if ON==[''] or x[2] in ON];CN,CT=(os.environ.get('CANCEL','-:0').split(':'));o=json.load(open(OUT)) if os.path.exists(OUT) else {}
def key(x):return f'{x[0]} {x[1].relative_to(root)[8:] if 0 else str(x[1].relative_to(root))[8:]} {x[2]}'
ORDER=os.environ.get('LAST','').split(',');S.sort(key=lambda x:x[2] in ORDER or ('COMMON' in ORDER and x[0]=='common'))
def rss(p):
    try:return int(re.search(r'VmRSS:\s+(\d+)',open(f'/proc/{p}/status').read())[1])/1048576
    except (OSError,TypeError):return 0
while any(key(x) not in o for x in S):
    t0=time.time()
    with T.LspSession(root,pathlib.Path('/home/user/bin/tcl-lsp-server-'+b),400) as s:
        C=s.client;pid=C.process.pid
        while not C.send_request('workspace/executeCommand',{'command':'tcl-lsp.workspaceDiagnosticsIdle'},timeout=LIM):time.sleep(1)
        print(f'== {b} scanned {time.time()-t0:.0f} s, {rss(pid):.1f} GB',flush=True);U={};ids=[];orig=C._send
        def spy(d,*a,**k):
            if d.get('method')=='textDocument/rename':ids.append(d['id'])
            return orig(d,*a,**k)
        C._send=spy;gone=[0];stop=threading.Event();peak=[0];cur=[0,'',0]
        def watch():
            while not stop.is_set():
                g=rss(pid);peak[0]=max(peak[0],g)
                if g>8:peak[0]=99;C.process.kill();return
                if cur[0] and cur[1]==CN and not gone[0] and time.time()-cur[0]>float(CT):gone[0]=time.time();C.send_notification('$/cancelRequest',{'id':ids[-1]});print(f'    {CN} cancelled after {gone[0]-cur[0]:.1f} s',flush=True)
                if cur[0] and time.time()-cur[0]>135+45*cur[2] and cur[2]<3:
                    cur[2]+=1;d=subprocess.run(['gdb','-p',str(pid),'-batch','-ex','set pagination off','-ex','thread apply all bt 45'],capture_output=True,text=True).stdout;open(OUT.replace('.json',f'-stacks-{cur[1]}-{cur[2]}.txt'),'w').write(d);print(f'    {cur[1]} still open after {time.time()-cur[0]:.0f} s, {g:.1f} GB, stacks',flush=True)
                time.sleep(.2)
        threading.Thread(target=watch,daemon=True).start()
        for x in S:
            q=key(x)
            if q in o:continue
            _,p,n,i=x;t=X[p]
            if p not in U:U[p]=s.open(p,'tcl8.6')
            l=t.count('\n',0,i);c=i-(t.rfind('\n',0,i)+1);a=time.time();peak[0]=0;dead=0;cur[:]=[a,n,0]
            try:
                r=C.send_request('textDocument/rename',{'textDocument':{'uri':U[p]},'position':{'line':l,'character':c},'newName':'zfresh'},timeout=LIM) or {};e=[(u,d['range']['start']['line'],d['range']['start']['character'],d['newText']) for u,v in (r.get('changes') or {}).items() for d in v]+[(z['textDocument']['uri'],d['range']['start']['line'],d['range']['start']['character'],d['newText']) for z in r.get('documentChanges') or [] if 'edits' in z for d in z['edits']];A=f'{len(e)} edits in {len({z[0] for z in e})} files '+' '.join(f'{u.split("/modules/")[-1]}:{y+1}:{h}' for u,y,h,_ in sorted(e))
            except TimeoutError:A=f'no answer in {LIM} s';dead=1
            except RuntimeError as err:A='refused '+re.sub(r'\s+',' ',str(err))
            except Exception as err:A='server gone '+type(err).__name__;dead=1
            cur[0]=0
            if peak[0]==99:A='killed by me, over 8 GB';dead=1
            o[q]={'words':W[n],'s':time.time()-a,'answer':A,'gb':peak[0]};json.dump(o,open(OUT,'w'),indent=1);print(f'  {q:52} words {W[n]:5} {time.time()-a:6.1f} s {peak[0]:.1f} GB {A[:130]}',flush=True)
            if gone[0] and n==CN:
                cpu=lambda:sum(int(v) for v in open(f'/proc/{pid}/stat').read().rsplit(')',1)[1].split()[11:13])/100
                for _ in range(10):
                    c0=cpu();time.sleep(1);print(f'      {time.time()-gone[0]:.1f} s after the cancel: cpu {(cpu()-c0)*100:.0f}% {rss(pid):.1f} GB',flush=True)
            if dead:break
        stop.set();C.process.kill()
os._exit(0)
